# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
import pytest
from urllib.request import Request

from krb_downloader.engine.downloader import DownloadError, SafeRedirectHandler


def test_https_redirect_cannot_downgrade_to_http():
    request = Request("https://source.example.test/file")
    with pytest.raises(DownloadError, match="HTTPS-to-HTTP"):
        SafeRedirectHandler().redirect_request(
            request, None, 302, "Found", {}, "http://source.example.test/file"
        )


def test_redirect_target_with_embedded_credentials_is_rejected():
    request = Request("https://source.example.test/file")
    with pytest.raises(DownloadError, match="credential-free"):
        SafeRedirectHandler().redirect_request(
            request, None, 302, "Found", {}, "https://user:secret@other.example.test/file"
        )


def test_redirect_target_with_unsupported_scheme_is_rejected():
    request = Request("https://source.example.test/file")
    with pytest.raises(DownloadError, match="credential-free"):
        SafeRedirectHandler().redirect_request(
            request, None, 302, "Found", {}, "file:///etc/passwd"
        )
