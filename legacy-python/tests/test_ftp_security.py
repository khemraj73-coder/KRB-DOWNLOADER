# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
import pytest

from krb_downloader.engine.downloader import DownloadError
from krb_downloader.protocols.ftp import FTPDownloader


@pytest.mark.parametrize("url", [
    "ftp://user%0d%0aDELE%20file:pass@example.test/file.bin",
    "ftp://example.test/file%0d%0aDELE%20file.bin",
])
def test_ftp_rejects_encoded_command_injection(url, tmp_path):
    with pytest.raises(DownloadError):
        FTPDownloader().download(url, tmp_path, allow_plaintext=True)


def test_ftp_rejects_query_and_fragment(tmp_path):
    with pytest.raises(DownloadError):
        FTPDownloader().download(
            "ftps://example.test/file.bin?token=secret", tmp_path
        )
