# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import pytest

PAYLOAD = bytes(index % 251 for index in range(512 * 1024))
RANGE_REQUESTS = []

class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/no-range":
            body = PAYLOAD
            self.send_response(200)
        else:
            start, end = 0, len(PAYLOAD) - 1
            value = self.headers.get("Range")
            if value:
                RANGE_REQUESTS.append(value)
                start, end = map(int, value.removeprefix("bytes=").split("-"))
                end = min(end, len(PAYLOAD)-1)
                self.send_response(206)
                self.send_header("Content-Range", f"bytes {start}-{end}/{len(PAYLOAD)}")
            else:
                self.send_response(200)
            body = PAYLOAD[start:end+1]
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("ETag", '"fixture-v1"')
        self.send_header("Content-Disposition", 'attachment; filename="fixture.bin"')
        self.end_headers()
        self.wfile.write(body)
    def log_message(self, *_):
        pass

@pytest.fixture
def server():
    RANGE_REQUESTS.clear()
    httpd = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=httpd.serve_forever, daemon=True)
    thread.start()
    yield f"http://127.0.0.1:{httpd.server_port}"
    httpd.shutdown()
    thread.join()
    RANGE_REQUESTS.clear()
