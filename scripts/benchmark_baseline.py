# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Reproducible local-only benchmark harness for KRB DOWNLOADER baselines.

Measures startup latency, idle RSS memory, local loopback HTTP throughput
(single-stream and 8-parallel segmented), validator-checked resume overhead,
and queue responsiveness without touching external networks.
"""
from __future__ import annotations

import argparse
import hashlib
import http.server
import json
import os
from pathlib import Path
import platform
import resource
import socketserver
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
SRC_DIR = ROOT / "src"
PAYLOAD_8MIB = bytes((i % 251) for i in range(8 * 1024 * 1024))
PAYLOAD_1MIB = bytes((i % 251) for i in range(1024 * 1024))
ETAG_VALUE = '"krb-bench-v1"'
LAST_MODIFIED_VALUE = "Wed, 23 Dec 2026 00:00:00 GMT"


class _QuietThreadingHTTPServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


class _BenchmarkHandler(http.server.BaseHTTPRequestHandler):
    range_requests_seen: list[tuple[int, int]] = []
    segment_delay_s: float = 0.0
    _lock = threading.Lock()

    def log_message(self, _format: str, *_args: object) -> None:
        return

    def _payload(self) -> bytes:
        return PAYLOAD_1MIB if self.path.startswith("/1mib.bin") else PAYLOAD_8MIB

    def _write_slowly(self, data: bytes) -> None:
        chunk_size = 128 * 1024
        for offset in range(0, len(data), chunk_size):
            if self.segment_delay_s > 0.0:
                time.sleep(self.segment_delay_s)
            try:
                self.wfile.write(data[offset : offset + chunk_size])
            except BrokenPipeError:
                return

    def do_HEAD(self) -> None:  # noqa: N802 - BaseHTTPRequestHandler API
        data = self._payload()
        self.send_response(200)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("ETag", ETAG_VALUE)
        self.send_header("Last-Modified", LAST_MODIFIED_VALUE)
        self.end_headers()

    def do_GET(self) -> None:  # noqa: N802 - BaseHTTPRequestHandler API
        data = self._payload()
        range_header = self.headers.get("Range")
        if range_header and range_header.startswith("bytes="):
            spec = range_header[len("bytes=") :].split(",", 1)[0].strip()
            start_s, end_s = spec.split("-", 1)
            start = int(start_s) if start_s else 0
            end = int(end_s) if end_s else len(data) - 1
            end = min(end, len(data) - 1)
            chunk = data[start : end + 1]
            with self._lock:
                self.range_requests_seen.append((start, end))
            self.send_response(206)
            self.send_header("Accept-Ranges", "bytes")
            self.send_header("Content-Range", f"bytes {start}-{end}/{len(data)}")
            self.send_header("Content-Length", str(len(chunk)))
            self.send_header("ETag", ETAG_VALUE)
            self.send_header("Last-Modified", LAST_MODIFIED_VALUE)
            self.end_headers()
            self._write_slowly(chunk)
            return
        self.send_response(200)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("ETag", ETAG_VALUE)
        self.send_header("Last-Modified", LAST_MODIFIED_VALUE)
        self.end_headers()
        self._write_slowly(data)


def _read_vmrss_kib(pid: int) -> int | None:
    status_path = Path(f"/proc/{pid}/status")
    if not status_path.exists():
        return None
    for line in status_path.read_text(encoding="utf-8", errors="replace").splitlines():
        if line.startswith("VmRSS:"):
            parts = line.split()
            if len(parts) >= 2 and parts[1].isdigit():
                return int(parts[1])
    return None


def measure_startup(iterations: int = 7) -> dict[str, Any]:
    env = {**os.environ, "PYTHONPATH": str(SRC_DIR)}
    cmd = [sys.executable, "-m", "krb_downloader", "--version"]
    samples_ms: list[float] = []
    child_rss_samples_kib: list[int] = []
    # Measure true CLI peak RSS via resource.getrusage(RUSAGE_CHILDREN) delta
    rss_before = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    for _ in range(iterations):
        t0 = time.perf_counter()
        proc = subprocess.Popen(  # noqa: S603 - fixed interpreter and literal flags
            cmd,
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        # Briefly sample child RSS once interpreter has started importing modules
        peak_sample = 0
        while proc.poll() is None:
            rss = _read_vmrss_kib(proc.pid)
            if rss is not None and rss > peak_sample:
                peak_sample = rss
            time.sleep(0.002)
        out, _err = proc.communicate(timeout=15)
        elapsed_ms = (time.perf_counter() - t0) * 1000.0
        if proc.returncode != 0 or __import__("krb_downloader._meta", fromlist=["__version__"]).__version__ not in out:
            raise RuntimeError(f"CLI --version benchmark failed: rc={proc.returncode}")
        samples_ms.append(elapsed_ms)
        if peak_sample > 0:
            child_rss_samples_kib.append(peak_sample)
    rss_after = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    max_child_rss_kib = max(
        [rss_after, rss_before, *child_rss_samples_kib]
        if (rss_after > 0 or child_rss_samples_kib)
        else [0]
    )
    return {
        "iterations": iterations,
        "median_ms": round(statistics.median(samples_ms), 2),
        "min_ms": round(min(samples_ms), 2),
        "max_ms": round(max(samples_ms), 2),
        "target_ms": 300.0,
        "cli_version_peak_rss_kib": max_child_rss_kib if max_child_rss_kib > 0 else None,
        "cli_version_peak_rss_mib": (
            round(max_child_rss_kib / 1024.0, 2) if max_child_rss_kib > 0 else None
        ),
    }


def measure_in_process_idle_rss() -> dict[str, Any]:
    if str(SRC_DIR) not in sys.path:
        sys.path.insert(0, str(SRC_DIR))
    import krb_downloader.cli  # noqa: F401
    import krb_downloader.engine.downloader  # noqa: F401
    import krb_downloader.engine.manager  # noqa: F401
    import krb_downloader.engine.queue  # noqa: F401
    import krb_downloader.engine.storage  # noqa: F401
    import krb_downloader.protocols.ftp  # noqa: F401
    import krb_downloader.protocols.hls  # noqa: F401
    import krb_downloader.integrations.loopback  # noqa: F401
    import krb_downloader.ui.links  # noqa: F401

    rss_kib = _read_vmrss_kib(os.getpid())
    return {
        "python_rss_kib_after_headless_imports": rss_kib,
        "python_rss_mib_after_headless_imports": (
            round(rss_kib / 1024.0, 2) if rss_kib is not None else None
        ),
        "target_mib": 60.0,
        "note": "Measured in headless Python process (CustomTkinter GUI not launched in Linux sandbox without tkinter).",
    }


def measure_loopback_throughput() -> dict[str, Any]:
    if str(SRC_DIR) not in sys.path:
        sys.path.insert(0, str(SRC_DIR))
    from krb_downloader.engine.downloader import HttpDownloader
    import urllib.request

    _BenchmarkHandler.range_requests_seen = []
    _BenchmarkHandler.segment_delay_s = 0.0
    server = _QuietThreadingHTTPServer(("127.0.0.1", 0), _BenchmarkHandler)
    port = server.server_address[1]
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()

    try:
        with tempfile.TemporaryDirectory(prefix="krb-bench-") as tmp:
            tmp_path = Path(tmp)
            url = f"http://127.0.0.1:{port}/8mib.bin"

            t0 = time.perf_counter()
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/1mib.bin") as resp:  # noqa: S310 - local loopback fixture
                raw_bytes = len(resp.read())
            raw_elapsed = max(time.perf_counter() - t0, 1e-9)
            line_rate_mib_s = (raw_bytes / (1024 * 1024)) / raw_elapsed

            single_dir = tmp_path / "single"
            single_dir.mkdir()
            single_start = time.perf_counter()
            single_out = HttpDownloader(segments=1, retries=2).download(
                url, single_dir, filename="single.bin"
            )
            single_elapsed = max(time.perf_counter() - single_start, 1e-9)
            if single_out.stat().st_size != len(PAYLOAD_8MIB):
                raise RuntimeError("Single-stream output size mismatch")
            single_mib_s = (len(PAYLOAD_8MIB) / (1024 * 1024)) / single_elapsed

            seg_dir = tmp_path / "seg8"
            seg_dir.mkdir()
            _BenchmarkHandler.range_requests_seen = []
            seg_start = time.perf_counter()
            seg_out = HttpDownloader(segments=8, retries=2).download(
                url, seg_dir, filename="seg8.bin"
            )
            seg_elapsed = max(time.perf_counter() - seg_start, 1e-9)
            if seg_out.stat().st_size != len(PAYLOAD_8MIB):
                raise RuntimeError("Segmented 8x output size mismatch")
            seg_mib_s = (len(PAYLOAD_8MIB) / (1024 * 1024)) / seg_elapsed
            range_reqs_fresh = len(_BenchmarkHandler.range_requests_seen)

            return {
                "payload_bytes": len(PAYLOAD_8MIB),
                "raw_1mib_loopback_mib_per_s": round(line_rate_mib_s, 2),
                "single_stream_8mib_mib_per_s": round(single_mib_s, 2),
                "single_stream_8mib_ms": round(single_elapsed * 1000.0, 2),
                "segmented_8x_8mib_mib_per_s": round(seg_mib_s, 2),
                "segmented_8x_8mib_ms": round(seg_elapsed * 1000.0, 2),
                "segmented_vs_single_ratio": round(seg_mib_s / max(single_mib_s, 1e-9), 2),
                "fresh_segment_range_requests": range_reqs_fresh,
            }
    finally:
        server.shutdown()
        server.server_close()


def measure_resume_overhead() -> dict[str, Any]:
    if str(SRC_DIR) not in sys.path:
        sys.path.insert(0, str(SRC_DIR))
    from krb_downloader.engine.downloader import HttpDownloader
    from krb_downloader.engine.state import save_state

    _BenchmarkHandler.range_requests_seen = []
    _BenchmarkHandler.segment_delay_s = 0.0
    server = _QuietThreadingHTTPServer(("127.0.0.1", 0), _BenchmarkHandler)
    port = server.server_address[1]
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()

    try:
        with tempfile.TemporaryDirectory(prefix="krb-resume-bench-") as tmp:
            tmp_path = Path(tmp)
            url = f"http://127.0.0.1:{port}/8mib.bin"
            headers_hash = hashlib.sha256(b"").hexdigest()
            url_hash = hashlib.sha256(url.encode("utf-8")).hexdigest()

            # 1. Single-stream resume after 25% (2 MiB of 8 MiB)
            single_dir = tmp_path / "single_resume"
            single_dir.mkdir()
            single_downloaded = 2 * 1024 * 1024
            single_part = single_dir / "single.bin.part"
            single_state_path = single_dir / "single.bin.state.json"
            single_part.write_bytes(PAYLOAD_8MIB[:single_downloaded])
            save_state(
                single_state_path,
                {
                    "url_hash": url_hash,
                    "headers_hash": headers_hash,
                    "size": len(PAYLOAD_8MIB),
                    "etag": ETAG_VALUE,
                    "last_modified": LAST_MODIFIED_VALUE,
                    "segments": 1,
                    "completed": [],
                    "segment_offsets": {},
                    "downloaded": single_downloaded,
                },
            )
            _BenchmarkHandler.range_requests_seen = []
            s_t0 = time.perf_counter()
            s_out = HttpDownloader(segments=1, retries=2).download(
                url, single_dir, filename="single.bin", resume=True
            )
            s_ms = (time.perf_counter() - s_t0) * 1000.0
            if s_out.stat().st_size != len(PAYLOAD_8MIB):
                raise RuntimeError("Single-stream resumed output size mismatch")
            single_all_ranges = list(_BenchmarkHandler.range_requests_seen)
            single_data_ranges = [r for r in single_all_ranges if r != (0, 0)]
            single_bytes_requested = sum((end - start + 1) for start, end in single_data_ranges)
            single_extra_bytes = single_bytes_requested - (len(PAYLOAD_8MIB) - single_downloaded)

            # 2. Segmented 8-worker resume with first 4 of 8 segments (4 MiB) already completed
            seg_dir = tmp_path / "seg_resume"
            seg_dir.mkdir()
            seg_count = 8
            seg_width = len(PAYLOAD_8MIB) // seg_count
            completed_indices = [0, 1, 2, 3]
            seg_downloaded = len(completed_indices) * seg_width
            seg_part = seg_dir / "seg.bin.part"
            seg_state_path = seg_dir / "seg.bin.state.json"
            with seg_part.open("wb") as handle:
                handle.truncate(len(PAYLOAD_8MIB))
                handle.write(PAYLOAD_8MIB[:seg_downloaded])
            save_state(
                seg_state_path,
                {
                    "url_hash": url_hash,
                    "headers_hash": headers_hash,
                    "size": len(PAYLOAD_8MIB),
                    "etag": ETAG_VALUE,
                    "last_modified": LAST_MODIFIED_VALUE,
                    "segments": seg_count,
                    "completed": completed_indices,
                    "segment_offsets": {str(i): seg_width for i in completed_indices},
                    "downloaded": seg_downloaded,
                },
            )
            _BenchmarkHandler.range_requests_seen = []
            seg_t0 = time.perf_counter()
            seg_out = HttpDownloader(segments=seg_count, retries=2).download(
                url, seg_dir, filename="seg.bin", resume=True
            )
            seg_ms = (time.perf_counter() - seg_t0) * 1000.0
            if seg_out.stat().st_size != len(PAYLOAD_8MIB):
                raise RuntimeError("Segmented resumed output size mismatch")
            seg_all_ranges = list(_BenchmarkHandler.range_requests_seen)
            seg_data_ranges = [r for r in seg_all_ranges if r != (0, 0)]
            seg_bytes_requested = sum((end - start + 1) for start, end in seg_data_ranges)
            seg_extra_bytes = seg_bytes_requested - (len(PAYLOAD_8MIB) - seg_downloaded)

            return {
                "payload_bytes": len(PAYLOAD_8MIB),
                "single_stream_resume": {
                    "downloaded_before_resume": single_downloaded,
                    "range_requests_on_resume": len(single_data_ranges),
                    "bytes_requested_on_resume": single_bytes_requested,
                    "extra_overhead_bytes": single_extra_bytes,
                    "elapsed_ms": round(s_ms, 2),
                },
                "segmented_8x_resume": {
                    "completed_segments_before_resume": len(completed_indices),
                    "downloaded_before_resume": seg_downloaded,
                    "range_requests_on_resume": len(seg_data_ranges),
                    "bytes_requested_on_resume": seg_bytes_requested,
                    "extra_overhead_bytes": seg_extra_bytes,
                    "elapsed_ms": round(seg_ms, 2),
                },
            }
    finally:
        server.shutdown()
        server.server_close()


def measure_queue_responsiveness() -> dict[str, Any]:
    if str(SRC_DIR) not in sys.path:
        sys.path.insert(0, str(SRC_DIR))
    from krb_downloader.engine.queue import DownloadQueue

    queue = DownloadQueue(max_concurrent=8)
    t0 = time.perf_counter()
    for i in range(50):
        queue.add(
            f"item-{i}",
            f"https://example.test/file-{i}.bin",
            f"file-{i}.bin",
            priority=i % 4,
            category="Archives",
        )
    enqueue_ms = (time.perf_counter() - t0) * 1000.0

    t1 = time.perf_counter()
    claimed = [queue.claim() for _ in range(8)]
    claim_ms = (time.perf_counter() - t1) * 1000.0

    t2 = time.perf_counter()
    queue.pause("item-10")
    queue.requeue("item-10")
    queue.cancel("item-11")
    control_ms = (time.perf_counter() - t2) * 1000.0

    return {
        "enqueued_items": 50,
        "enqueue_50_ms": round(enqueue_ms, 3),
        "claim_8_ms": round(claim_ms, 3),
        "pause_requeue_cancel_ms": round(control_ms, 3),
        "claimed_count": sum(1 for item in claimed if item is not None),
    }


def machine_info() -> dict[str, Any]:
    cpu_model = platform.processor() or platform.machine()
    cpuinfo = Path("/proc/cpuinfo")
    if cpuinfo.exists():
        for line in cpuinfo.read_text(encoding="utf-8", errors="replace").splitlines():
            if line.lower().startswith("model name"):
                cpu_model = line.split(":", 1)[1].strip()
                break
    mem_kib: int | None = None
    meminfo = Path("/proc/meminfo")
    if meminfo.exists():
        for line in meminfo.read_text(encoding="utf-8", errors="replace").splitlines():
            if line.startswith("MemTotal:"):
                parts = line.split()
                if len(parts) >= 2 and parts[1].isdigit():
                    mem_kib = int(parts[1])
                break
    return {
        "os": platform.platform(),
        "machine": platform.machine(),
        "cpu_model": cpu_model,
        "cpu_count": os.cpu_count(),
        "ram_gib": round(mem_kib / (1024 * 1024), 2) if mem_kib else None,
        "python_version": platform.python_version(),
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Run KRB DOWNLOADER local Python baseline benchmarks.")
    parser.add_argument("--json", action="store_true", help="Emit full JSON result to stdout.")
    parser.add_argument("--startup-runs", type=int, default=7, help="Number of CLI startup runs.")
    args = parser.parse_args(argv)

    report = {
        "machine": machine_info(),
        "startup": measure_startup(args.startup_runs),
        "idle_memory": measure_in_process_idle_rss(),
        "loopback_throughput": measure_loopback_throughput(),
        "resume_overhead": measure_resume_overhead(),
        "queue_responsiveness": measure_queue_responsiveness(),
    }
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print("KRB DOWNLOADER — Local Python Baseline Benchmarks")
        print(f"Machine: {report['machine']['cpu_model']} ({report['machine']['cpu_count']} CPUs), Python {report['machine']['python_version']}")
        print(f"CLI startup median: {report['startup']['median_ms']} ms (target < 300 ms)")
        print(f"CLI --version peak RSS: {report['startup']['cli_version_peak_rss_mib']} MiB; headless import RSS: {report['idle_memory']['python_rss_mib_after_headless_imports']} MiB (target < 60 MiB)")
        print(f"Loopback 8 MiB single-stream: {report['loopback_throughput']['single_stream_8mib_mib_per_s']} MiB/s")
        print(f"Loopback 8 MiB 8-segment:     {report['loopback_throughput']['segmented_8x_8mib_mib_per_s']} MiB/s")
        sr = report["resume_overhead"]["single_stream_resume"]
        gr = report["resume_overhead"]["segmented_8x_resume"]
        print(f"Resume single-stream extra overhead: {sr['extra_overhead_bytes']} bytes ({sr['range_requests_on_resume']} range req, {sr['bytes_requested_on_resume']} B requested)")
        print(f"Resume 8x-segmented extra overhead:  {gr['extra_overhead_bytes']} bytes ({gr['range_requests_on_resume']} range reqs, {gr['bytes_requested_on_resume']} B requested)")
        print(f"Queue responsiveness:         enqueue 50={report['queue_responsiveness']['enqueue_50_ms']} ms, claim 8={report['queue_responsiveness']['claim_8_ms']} ms")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
