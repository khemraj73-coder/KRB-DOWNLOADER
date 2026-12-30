# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import pytest

PAYLOAD = bytes(index % 251 for index in range(512 * 1024))
RANGE_REQUESTS = []
USER_AGENTS = []
CUSTOM_HEADERS_SEEN = []
COUNTER_LOCK = threading.Lock()


class Handler(BaseHTTPRequestHandler):
    retry_remaining = 0
    drop_remaining = 0
    cross_origin_target = None
    etag_value = '"fixture-v1"'

    def do_GET(self):
        USER_AGENTS.append(self.headers.get("User-Agent", ""))
        if self.path == "/playlist.m3u8":
            body = b"#EXTM3U\n#EXTINF:4,\nsegment.ts\n#EXT-X-ENDLIST\n"
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Content-Type", "application/vnd.apple.mpegurl")
            self.end_headers()
            self.wfile.write(body)
            return
        if self.path == "/cross-origin-redirect":
            self.send_response(302)
            self.send_header("Location", Handler.cross_origin_target)
            self.end_headers()
            return
        if self.path == "/requires-header-redirect":
            self.send_response(302)
            self.send_header("Location", "/requires-header")
            self.end_headers()
            return
        if self.path == "/public":
            CUSTOM_HEADERS_SEEN.append(self.headers.get("X-Download-Key"))
        if self.path == "/requires-header" and self.headers.get("X-Download-Key") != "fixture-secret":
            self.send_response(403)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        if self.path == "/redirect":
            self.send_response(302)
            self.send_header("Location", "/file")
            self.end_headers()
            return
        if self.path == "/retry-once":
            with COUNTER_LOCK:
                should_retry = Handler.retry_remaining > 0
                if should_retry:
                    Handler.retry_remaining -= 1
            if should_retry:
                self.send_response(429)
                self.send_header("Retry-After", "0")
                self.send_header("Content-Length", "0")
                self.end_headers()
                return
        payload = {
            "/empty": b"",
            "/tiny": b"x",
        }.get(self.path, PAYLOAD)
        value = self.headers.get("Range")
        if self.path in {"/no-range", "/unknown-size"} or (
            self.path == "/ignore-after-probe" and value != "bytes=0-0"
        ):
            body = payload
            self.send_response(200)
        else:
            start, end = 0, len(payload) - 1
            if value:
                RANGE_REQUESTS.append(value)
                start_text, end_text = value.removeprefix("bytes=").split("-", 1)
                start = int(start_text)
                end = int(end_text) if end_text else len(payload) - 1
                end = min(end, len(payload) - 1)
                self.send_response(206)
                if self.path == "/wrong-range" and value != "bytes=0-0":
                    self.send_header("Content-Range", f"bytes 0-{len(payload) - 1}/{len(payload)}")
                else:
                    self.send_header("Content-Range", f"bytes {start}-{end}/{len(payload)}")
            else:
                self.send_response(200)
            body = payload[start:end + 1]
        if self.path != "/unknown-size":
            self.send_header("Content-Length", str(len(body)))
        self.send_header("Accept-Ranges", "bytes")
        if self.path == "/encoded":
            self.send_header("Content-Encoding", "gzip")
        self.send_header("ETag", Handler.etag_value)
        self.send_header("Content-Disposition", 'attachment; filename="fixture.bin"')
        self.end_headers()
        if self.path == "/drop-once" and len(body) > 1:
            with COUNTER_LOCK:
                should_drop = Handler.drop_remaining > 0
                if should_drop:
                    Handler.drop_remaining -= 1
            if should_drop:
                self.wfile.write(body[:len(body) // 2])
                self.wfile.flush()
                self.connection.shutdown(1)
                return
        self.wfile.write(body)

    def log_message(self, *_):
        pass


@pytest.fixture
def server():
    RANGE_REQUESTS.clear()
    USER_AGENTS.clear()
    CUSTOM_HEADERS_SEEN.clear()
    Handler.cross_origin_target = None
    Handler.etag_value = '"fixture-v1"'
    Handler.retry_remaining = 0
    Handler.drop_remaining = 0
    httpd = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=httpd.serve_forever, daemon=True)
    thread.start()
    yield f"http://127.0.0.1:{httpd.server_port}"
    httpd.shutdown()
    thread.join()
    RANGE_REQUESTS.clear()
