# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Khemraj Bhattarai
import pytest
from conftest import PAYLOAD
from krb_downloader.engine.downloader import DownloadError, HttpDownloader, safe_filename

def test_segmented_download_is_exact(server, tmp_path):
    result = HttpDownloader(segments=4).download(server + "/file", tmp_path)
    assert result.name == "fixture.bin"
    assert result.read_bytes() == PAYLOAD

def test_single_stream_download(server, tmp_path):
    result = HttpDownloader(segments=1).download(server + "/file", tmp_path)
    assert result.read_bytes() == PAYLOAD

def test_filename_sanitisation():
    assert safe_filename("../../bad:name?.exe") == "bad_name_.exe"

def test_unsupported_scheme(tmp_path):
    with pytest.raises(DownloadError):
        HttpDownloader().download("magnet:?xt=urn:btih:example", tmp_path)

def test_skip_existing_file(server, tmp_path):
    existing = tmp_path / "fixture.bin"
    existing.write_bytes(b"preserve")
    assert HttpDownloader().download(server + "/file", tmp_path, conflict="skip").read_bytes() == b"preserve"

def test_server_ignoring_ranges_falls_back(server, tmp_path):
    result = HttpDownloader(segments=4).download(server + "/no-range", tmp_path)
    assert result.read_bytes() == PAYLOAD
