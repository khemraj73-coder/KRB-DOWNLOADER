# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
"""Authenticated loopback-only handoff endpoint for the optional browser extension."""
from __future__ import annotations

import hmac
import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any
from collections.abc import Callable
from urllib.parse import urlsplit


class LoopbackServer(ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = False


def create_handler(token: str, extension_origins: set[str],
                   enqueue: Callable[[str, str | None], Any]):
    if len(token) < 32:
        raise ValueError("Loopback token must contain at least 32 characters")

    class Handler(BaseHTTPRequestHandler):
        server_version = "KRB-LOCAL"
        sys_version = ""

        def log_message(self, *_args) -> None:
            return

        def _origin_ok(self) -> bool:
            origin = self.headers.get("Origin", "")
            return origin in extension_origins

        def _host_ok(self) -> bool:
            expected = f"127.0.0.1:{self.server.server_port}"
            return self.headers.get("Host", "").lower() == expected.lower()

        def _reply(self, status: int, body: dict[str, Any]) -> None:
            payload = json.dumps(body).encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(payload)))
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Content-Type-Options", "nosniff")
            if self._origin_ok():
                self.send_header("Access-Control-Allow-Origin", self.headers["Origin"])
                self.send_header("Vary", "Origin")
            self.end_headers()
            self.wfile.write(payload)

        def do_OPTIONS(self) -> None:
            if not self._origin_ok() or not self._host_ok():
                self._reply(403, {"error": "origin or host rejected"})
                return
            self.send_response(204)
            self.send_header("Access-Control-Allow-Origin", self.headers["Origin"])
            self.send_header("Access-Control-Allow-Methods", "POST, OPTIONS")
            self.send_header("Access-Control-Allow-Headers", "Authorization, Content-Type")
            self.send_header("Access-Control-Max-Age", "300")
            self.end_headers()

        def do_POST(self) -> None:
            if self.path != "/download":
                self._reply(404, {"error": "not found"})
                return
            if not self._origin_ok() or not self._host_ok():
                self._reply(403, {"error": "origin or host rejected"})
                return
            supplied = self.headers.get("Authorization", "")
            expected = f"Bearer {token}"
            if not hmac.compare_digest(supplied, expected):
                self._reply(401, {"error": "unauthorized"})
                return
            if self.headers.get("Content-Type", "").split(";", 1)[0].strip().lower() != "application/json":
                self._reply(415, {"error": "application/json required"})
                return
            try:
                length = int(self.headers.get("Content-Length", "0"))
            except ValueError:
                self._reply(400, {"error": "invalid content length"})
                return
            if not 1 <= length <= 16384:
                self._reply(413, {"error": "request size rejected"})
                return
            try:
                payload = json.loads(self.rfile.read(length))
            except (json.JSONDecodeError, UnicodeDecodeError):
                self._reply(400, {"error": "invalid JSON"})
                return
            if not isinstance(payload, dict):
                self._reply(400, {"error": "JSON object required"})
                return
            url = payload.get("url")
            filename = payload.get("filename")
            try:
                parsed = urlsplit(url) if isinstance(url, str) else None
            except ValueError:
                parsed = None
            if (parsed is None or len(url) > 8192
                    or any(ord(char) < 32 or ord(char) == 127 for char in url)
                    or parsed.scheme.lower() not in {"http", "https"}
                    or not parsed.hostname or parsed.username is not None or parsed.password is not None):
                self._reply(400, {"error": "only credential-free HTTP/HTTPS URLs are accepted"})
                return
            if filename is not None and (not isinstance(filename, str) or len(filename) > 240):
                self._reply(400, {"error": "invalid filename"})
                return
            try:
                result = enqueue(url, filename)
            except Exception:
                self._reply(503, {"error": "desktop app could not queue the download"})
                return
            self._reply(202, {"accepted": True, "id": str(result)})

    return Handler


def start_loopback_server(token: str, extension_origins: set[str],
                          enqueue: Callable[[str, str | None], Any],
                          port: int = 8765) -> tuple[LoopbackServer, threading.Thread]:
    server = LoopbackServer(("127.0.0.1", port),
                            create_handler(token, extension_origins, enqueue))
    thread = threading.Thread(target=server.serve_forever, name="krb-loopback", daemon=True)
    thread.start()
    return server, thread
