# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
import pytest

from krb_downloader.engine.downloader import DownloadError
from krb_downloader.ui.links import download_metadata


@pytest.mark.parametrize(("url", "expected"), [
    ("https://downloads.example.test/release.zip", ("release.zip", "Archives")),
    ("https://downloads.example.test/path/report.pdf?signature=private",
     ("report.pdf", "Documents")),
    ("https://downloads.example.test/", ("downloads.example.test", "Other")),
])
def test_download_metadata(url, expected):
    assert download_metadata(url) == expected


@pytest.mark.parametrize("url", [
    "ftp://downloads.example.test/file.zip",
    "https://user:password@downloads.example.test/file.zip",
    "https://downloads.example.test:invalid/file.zip",
    "not a URL",
])
def test_download_metadata_rejects_unsafe_urls(url):
    with pytest.raises(DownloadError):
        download_metadata(url)


def test_download_metadata_sanitises_filename():
    assert download_metadata("https://downloads.example.test/a%3Abad%3Fname.exe") == (
        "a_bad_name.exe", "Programs"
    )
