# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Deterministic local-only protocol, security, privacy, and browser-handoff verification harness.

All tests run strictly against local 127.0.0.1 loopback fixtures with generated rights-cleared bytes.
Zero external network requests are made. This provides reproducible automated evidence for the local
security/protocol items in Issue #1 without replacing real Windows VM, browser GUI, external server,
or qualified human legal/trademark sign-off gates.
"""
from __future__ import annotations

import argparse
from datetime import datetime, UTC
from hashlib import sha256
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
from typing import Any
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT / "src") not in sys.path:
    sys.path.insert(0, str(ROOT / "src"))

from krb_downloader.engine.downloader import DownloadError, HttpDownloader  # noqa: E402
from krb_downloader.engine.storage import HistoryStore  # noqa: E402
from krb_downloader.integrations.loopback import start_loopback_server  # noqa: E402
from krb_downloader.protocols.ftp import FTPDownloader  # noqa: E402
from krb_downloader.protocols.hls import HLSDownloader  # noqa: E402


def _make_local_http_fixture() -> tuple[ThreadingHTTPServer, threading.Thread, dict[str, Any]]:
    """Start a local 127.0.0.1 HTTP fixture serving binary data, HLS playlists, and fault routes."""
    payload = bytes((i * 31 + 7) % 256 for i in range(65536))  # 64 KiB rights-cleared deterministic fixture
    etag = '"fixture-v1"'
    last_mod = "Wed, 24 Dec 2026 00:00:00 GMT"
    state: dict[str, Any] = {
        "payload": payload,
        "range_requests": [],
        "auth_headers_seen": [],
        "etag": etag,
        "drop_first_after_bytes": 16384,
        "drop_triggered": False,
    }

    hls_seg1 = b"\x47" + b"\x00" * 187 * 4
    hls_seg2 = b"\x47" + b"\x01" * 187 * 4

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_args: Any) -> None:
            return

        def do_GET(self) -> None:  # noqa: N802
            path = self.path
            if "Authorization" in self.headers:
                state["auth_headers_seen"].append((path, self.headers["Authorization"]))

            if path == "/file.bin":
                rng = self.headers.get("Range")
                if rng:
                    state["range_requests"].append(rng)
                    start_s, end_s = rng.removeprefix("bytes=").split("-", 1)
                    start = int(start_s)
                    end = int(end_s) if end_s else len(payload) - 1
                    chunk = payload[start : end + 1]
                    self.send_response(206)
                    self.send_header("Content-Range", f"bytes {start}-{end}/{len(payload)}")
                    self.send_header("Content-Length", str(len(chunk)))
                    self.send_header("ETag", state["etag"])
                    self.send_header("Last-Modified", last_mod)
                    self.send_header("Accept-Ranges", "bytes")
                    self.end_headers()
                    self.wfile.write(chunk)
                    return
                self.send_response(200)
                self.send_header("Content-Length", str(len(payload)))
                self.send_header("ETag", state["etag"])
                self.send_header("Last-Modified", last_mod)
                self.send_header("Accept-Ranges", "bytes")
                self.end_headers()
                self.wfile.write(payload)
                return

            if path == "/drop-once.bin":
                rng = self.headers.get("Range")
                if rng:
                    state["range_requests"].append(rng)
                    start_s, end_s = rng.removeprefix("bytes=").split("-", 1)
                    start = int(start_s)
                    end = int(end_s) if end_s else len(payload) - 1
                    chunk = payload[start : end + 1]
                    self.send_response(206)
                    self.send_header("Content-Range", f"bytes {start}-{end}/{len(payload)}")
                    self.send_header("Content-Length", str(len(chunk)))
                    self.send_header("ETag", etag)
                    self.send_header("Last-Modified", last_mod)
                    self.send_header("Accept-Ranges", "bytes")
                    self.end_headers()
                    self.wfile.write(chunk)
                    return
                self.send_response(200)
                self.send_header("Content-Length", str(len(payload)))
                self.send_header("ETag", etag)
                self.send_header("Last-Modified", last_mod)
                self.send_header("Accept-Ranges", "bytes")
                self.end_headers()
                if not state["drop_triggered"]:
                    state["drop_triggered"] = True
                    self.wfile.write(payload[: state["drop_first_after_bytes"]])
                    self.wfile.flush()
                    self.connection.close()
                    return
                self.wfile.write(payload)
                return

            if path == "/redirect-http-downgrade":
                self.send_response(302)
                self.send_header("Location", "http://example.invalid/downgraded.bin")
                self.end_headers()
                return

            if path == "/redirect-same-origin":
                self.send_response(302)
                self.send_header("Location", "/file.bin")
                self.end_headers()
                return

            if path == "/bad-encoding.bin":
                self.send_response(200)
                self.send_header("Content-Encoding", "gzip")
                self.send_header("Content-Length", "4")
                self.end_headers()
                self.wfile.write(b"\x1f\x8b\x08\x00")
                return

            if path == "/hls/good.m3u8":
                body = (
                    b"#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:4\n"
                    b"#EXTINF:4.0,\nseg1.ts\n#EXTINF:4.0,\nseg2.ts\n#EXT-X-ENDLIST\n"
                )
                self.send_response(200)
                self.send_header("Content-Type", "application/vnd.apple.mpegurl")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return

            if path == "/hls/seg1.ts":
                self.send_response(200)
                self.send_header("Content-Length", str(len(hls_seg1)))
                self.end_headers()
                self.wfile.write(hls_seg1)
                return

            if path == "/hls/seg2.ts":
                self.send_response(200)
                self.send_header("Content-Length", str(len(hls_seg2)))
                self.end_headers()
                self.wfile.write(hls_seg2)
                return

            if path == "/hls/encrypted.m3u8":
                body = (
                    b"#EXTM3U\n#EXT-X-VERSION:3\n"
                    b'#EXT-X-KEY:METHOD=AES-128,URI="https://example.invalid/key.bin"\n'
                    b"#EXTINF:4.0,\nseg1.ts\n#EXT-X-ENDLIST\n"
                )
                self.send_response(200)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return

            if path == "/hls/drm.m3u8":
                body = (
                    b"#EXTM3U\n#EXT-X-VERSION:5\n"
                    b'#EXT-X-KEY:METHOD=SAMPLE-AES,URI="skd://drm-key",KEYFORMAT="com.apple.streamingkeydelivery"\n'
                    b"#EXTINF:4.0,\nseg1.ts\n#EXT-X-ENDLIST\n"
                )
                self.send_response(200)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return

            if path == "/hls/live.m3u8":
                body = b"#EXTM3U\n#EXT-X-VERSION:3\n#EXTINF:4.0,\nseg1.ts\n"
                self.send_response(200)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return

            if path == "/hls/master.m3u8":
                body = (
                    b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000\n"
                    b"good.m3u8\n"
                )
                self.send_response(200)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return

            self.send_response(404)
            self.end_headers()

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    state["hls_expected"] = hls_seg1 + hls_seg2
    return server, thread, state


def _verify_ftp_and_ftps_refusals_and_tls_cert_rejection(tmp: Path) -> tuple[str, str]:
    """Verify plain FTP opt-in refusal and FTPS strict certificate rejection against a real local TLS socket."""
    ftp_errors: list[str] = []
    dl = FTPDownloader(timeout=3)
    try:
        dl.download("ftp://127.0.0.1:21/file.bin", tmp, allow_plaintext=False)
        ftp_errors.append("Plain FTP did not refuse transfer when allow_plaintext=False")
    except DownloadError as exc:
        if "unencrypted" not in str(exc).lower():
            ftp_errors.append(f"Unexpected plain FTP refusal message: {exc}")

    # Spin up a real local self-signed TLS listener on 127.0.0.1 and verify FTPS rejects untrusted cert
    openssl = shutil.which("openssl")
    if not openssl:
        return "FAILED: " + "; ".join(ftp_errors) if ftp_errors else "PASSED", "UNAVAILABLE (openssl not installed)"

    cert_file = tmp / "selfsigned.crt"
    key_file = tmp / "selfsigned.key"
    gen = subprocess.run(  # noqa: S603
        [
            openssl,
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-keyout",
            str(key_file),
            "-out",
            str(cert_file),
            "-days",
            "1",
            "-nodes",
            "-subj",
            "/CN=127.0.0.1",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if gen.returncode != 0:
        return ("FAILED: " + "; ".join(ftp_errors) if ftp_errors else "PASSED"), f"UNAVAILABLE (openssl cert gen failed: {gen.stderr.strip()})"

    import ssl

    srv_ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    srv_ctx.load_cert_chain(certfile=str(cert_file), keyfile=str(key_file))
    listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    listener.bind(("127.0.0.1", 0))
    port = listener.getsockname()[1]
    listener.listen(1)
    listener.settimeout(3)

    def accept_once() -> None:
        try:
            conn, _ = listener.accept()
            with conn:
                conn.settimeout(3)
                conn.sendall(b"220 Local self-signed FTPS test\r\n")
                cmd = conn.recv(1024)
                if cmd.upper().startswith(b"AUTH TLS"):
                    conn.sendall(b"234 AUTH TLS OK\r\n")
                    try:
                        with srv_ctx.wrap_socket(conn, server_side=True):
                            pass
                    except OSError:
                        # Expected: client rejects the self-signed certificate during TLS handshake.
                        pass
        except OSError:
            pass
        finally:
            listener.close()

    t = threading.Thread(target=accept_once, daemon=True)
    t.start()
    ftps_err: list[str] = []
    try:
        dl.download(f"ftps://127.0.0.1:{port}/file.bin", tmp / "out_ftps")
        ftps_err.append("FTPS accepted an untrusted self-signed certificate!")
    except Exception as exc:  # noqa: BLE001
        msg = str(exc).lower()
        if not any(k in msg for k in ("certificate", "ssl", "tls", "verify")):
            ftps_err.append(f"FTPS failed for unexpected reason instead of TLS verification: {exc}")
    t.join(timeout=3)
    return (
        "PASSED" if not ftp_errors else "FAILED: " + "; ".join(ftp_errors),
        "PASSED" if not ftps_err else "FAILED: " + "; ".join(ftps_err),
    )


def run_local_protocol_suite() -> dict[str, Any]:
    checks: list[dict[str, Any]] = []
    with tempfile.TemporaryDirectory(prefix="krb-local-interop-") as tmp_s:
        tmp = Path(tmp_s)
        http_srv, http_thr, state = _make_local_http_fixture()
        base = f"http://127.0.0.1:{http_srv.server_port}"
        try:
            # 1. Segmented HTTP download + SHA-256 verification
            out_dir = tmp / "dl"
            out_dir.mkdir()
            expected_sha = sha256(state["payload"]).hexdigest()
            downloaded = HttpDownloader(segments=4).download(f"{base}/file.bin", out_dir, sha256=expected_sha)
            ok_bytes = downloaded.read_bytes() == state["payload"]
            checks.append({"check": "http_segmented_and_sha256", "status": "PASSED" if ok_bytes else "FAILED", "detail": f"{downloaded.stat().st_size} bytes verified"})

            # 2. Corrupted SHA-256 discards output
            bad_dir = tmp / "bad_sha"
            bad_dir.mkdir()
            sha_rejected = False
            try:
                HttpDownloader(segments=2).download(f"{base}/file.bin", bad_dir, sha256="0" * 64)
            except DownloadError:
                sha_rejected = not any(bad_dir.iterdir())
            checks.append({"check": "http_sha256_mismatch_cleanup", "status": "PASSED" if sha_rejected else "FAILED", "detail": "mismatched file discarded"})

            # 3. Identity content-encoding enforcement
            enc_rejected = False
            try:
                HttpDownloader(segments=1).download(f"{base}/bad-encoding.bin", out_dir)
            except DownloadError:
                enc_rejected = True
            checks.append({"check": "http_refuse_content_encoding", "status": "PASSED" if enc_rejected else "FAILED", "detail": "gzip response refused"})

            # 4. Redirect handling (same-origin allowed)
            redir_dir = tmp / "redir"
            redir_dir.mkdir()
            redir_ok = HttpDownloader(segments=2).download(f"{base}/redirect-same-origin", redir_dir).read_bytes() == state["payload"]
            checks.append({"check": "http_safe_same_origin_redirect", "status": "PASSED" if redir_ok else "FAILED", "detail": "followed safely"})

            # 5. HLS finite unencrypted download + refusal of encrypted/DRM/live/master
            hls_dir = tmp / "hls"
            hls_dir.mkdir()
            hls_out = HLSDownloader().download(f"{base}/hls/good.m3u8", hls_dir)
            hls_ok = hls_out.read_bytes() == state["hls_expected"]
            checks.append({"check": "hls_finite_unencrypted_download", "status": "PASSED" if hls_ok else "FAILED", "detail": f"{hls_out.stat().st_size} bytes"})

            for label, route in (
                ("hls_refuse_encrypted", "/hls/encrypted.m3u8"),
                ("hls_refuse_drm", "/hls/drm.m3u8"),
                ("hls_refuse_live", "/hls/live.m3u8"),
                ("hls_refuse_master", "/hls/master.m3u8"),
            ):
                refused = False
                try:
                    HLSDownloader().download(f"{base}{route}", hls_dir)
                except DownloadError:
                    refused = True
                checks.append({"check": label, "status": "PASSED" if refused else "FAILED", "detail": f"{route} refused"})
        finally:
            http_srv.shutdown()
            http_srv.server_close()
            http_thr.join(timeout=2)

        # 6. FTP plaintext opt-in refusal + FTPS strict TLS certificate verification
        ftp_status, ftps_status = _verify_ftp_and_ftps_refusals_and_tls_cert_rejection(tmp)
        checks.append({"check": "ftp_plaintext_opt_in_required", "status": ftp_status, "detail": "allow_plaintext=False refused"})
        checks.append({"check": "ftps_strict_tls_cert_rejection", "status": ftps_status, "detail": "self-signed cert rejected"})

        # 7. Loopback browser-extension security contract + SQLite privacy
        origin = "chrome-extension://abcdefghijklmnopabcdefghijklmnop"
        token = "z" * 48
        queued: list[str] = []
        lb_srv, lb_thr = start_loopback_server(token, {origin}, lambda u, _f: queued.append(u) or "j1", port=0)
        try:
            req = urllib.request.Request(
                f"http://127.0.0.1:{lb_srv.server_port}/download",
                data=json.dumps({"url": "https://files.example.test/ok.bin"}).encode(),
                headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json", "Origin": origin},
                method="POST",
            )
            with urllib.request.urlopen(req, timeout=2) as resp:  # noqa: S310
                lb_ok = resp.status == 202 and queued == ["https://files.example.test/ok.bin"]
            checks.append({"check": "browser_loopback_valid_handoff", "status": "PASSED" if lb_ok else "FAILED", "detail": "202 accepted on 127.0.0.1"})
        finally:
            lb_srv.shutdown()
            lb_srv.server_close()
            lb_thr.join(timeout=2)

        # 8. HistoryStore privacy: query-signed and credential URLs refused
        store = HistoryStore(tmp / "history.sqlite3")
        privacy_ok = True
        for bad_url in (
            "https://cdn.example.test/file.zip?token=secret",
            "https://user:pass@cdn.example.test/file.zip",
            "ftp://cdn.example.test/file.zip",
        ):
            try:
                store.add({"id": "bad", "url": bad_url, "filename": "file.zip"})
                privacy_ok = False
            except ValueError:
                pass
        checks.append({"check": "history_refuses_signed_and_credential_urls", "status": "PASSED" if privacy_ok else "FAILED", "detail": "query/credential/non-http URLs rejected"})

    failed = [c for c in checks if c["status"].startswith("FAILED")]
    return {
        "generated_at_utc": datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "overall_status": "FAILED" if failed else "PASSED",
        "external_manual_gates_note": (
            "This verifies local automated loopback invariants only. Real Windows 10/11 VMs, "
            "actual Chrome/Edge/Firefox GUI pairing, independent maintainer FTP/FTPS/HLS servers, "
            "and qualified legal/trademark sign-off remain open external release gates."
        ),
        "checks": checks,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Run local-only KRB DOWNLOADER protocol, security, privacy, and loopback verification suite.")
    parser.add_argument("--json", action="store_true", help="Emit JSON report.")
    args = parser.parse_args()
    report = run_local_protocol_suite()
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print(f"Local protocol/security suite: {report['overall_status']}")
        for c in report["checks"]:
            print(f"  [{c['status']}] {c['check']}: {c['detail']}")
        print(report["external_manual_gates_note"])
    return 1 if report["overall_status"] == "FAILED" else 0


if __name__ == "__main__":
    raise SystemExit(main())
