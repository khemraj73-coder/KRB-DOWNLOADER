# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
import sys

import pytest

from krb_downloader import cli


def test_cli_passes_http_headers_proxy_and_checksum(monkeypatch, tmp_path):
    captured = {}

    class FakeDownloader:
        def __init__(self, **kwargs):
            captured["options"] = kwargs

        def download(self, url, output, **kwargs):
            captured["download"] = (url, output, kwargs)
            return output / "result.bin"

    monkeypatch.setattr(cli, "HttpDownloader", FakeDownloader)
    monkeypatch.setattr(sys, "argv", [
        "krb-downloader", "https://files.example.test/result.bin",
        "-o", str(tmp_path), "--header", "X-Test: yes",
        "--proxy", "http://127.0.0.1:8080", "--sha256", "a" * 64,
    ])
    assert cli.main() == 0
    assert captured["options"]["proxies"] == {
        "http": "http://127.0.0.1:8080",
        "https": "http://127.0.0.1:8080",
    }
    assert captured["download"][2]["headers"] == {"X-Test": "yes"}
    assert captured["download"][2]["sha256"] == "a" * 64


def test_cli_refuses_plain_ftp_without_explicit_opt_in(monkeypatch):
    monkeypatch.setattr(sys, "argv", ["krb-downloader", "ftp://files.example.test/a.bin"])
    with pytest.raises(SystemExit) as error:
        cli.main()
    assert error.value.code == 2


def test_cli_requires_http_scheme_for_http_protocol(monkeypatch):
    monkeypatch.setattr(sys, "argv", [
        "krb-downloader", "ftp://files.example.test/a.bin", "--protocol", "http"
    ])
    with pytest.raises(SystemExit) as error:
        cli.main()
    assert error.value.code == 2
