# SPDX-License-Identifier: LicenseRef-KRB-Proprietary
# Copyright (c) 2026 Khemraj Bhattarai
import pytest

from conftest import PAYLOAD

from krb_downloader.engine.downloader import DownloadError
from krb_downloader.protocols.ftp import FTPDownloader
from krb_downloader.protocols.hls import HLSDownloader, parse_playlist


def test_plain_hls_media_playlist():
    urls = parse_playlist(
        "#EXTM3U\n#EXTINF:4.0,\nseg-1.ts\n#EXTINF:4.0,\nseg-2.ts\n#EXT-X-ENDLIST\n",
        "https://media.example.test/path/list.m3u8",
    )
    assert urls == [
        "https://media.example.test/path/seg-1.ts",
        "https://media.example.test/path/seg-2.ts",
    ]


@pytest.mark.parametrize("key", [
    "#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"",
    "#EXT-X-SESSION-KEY:METHOD=SAMPLE-AES",
])
def test_hls_encryption_is_refused(key):
    with pytest.raises(DownloadError, match="Encrypted"):
        parse_playlist(f"#EXTM3U\n{key}\nseg.ts\n#EXT-X-ENDLIST\n",
                       "https://media.example.test/list.m3u8")


def test_hls_live_and_master_playlists_are_refused():
    with pytest.raises(DownloadError, match="Live"):
        parse_playlist("#EXTM3U\n#EXTINF:4,\nseg.ts\n",
                       "https://media.example.test/list.m3u8")
    with pytest.raises(DownloadError, match="Master"):
        parse_playlist("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1000\nchild.m3u8\n",
                       "https://media.example.test/list.m3u8")


def test_plain_ftp_requires_explicit_opt_in(tmp_path):
    with pytest.raises(DownloadError, match="unencrypted"):
        FTPDownloader().download("ftp://example.test/file.bin", tmp_path)


def test_ftp_rejects_invalid_scheme(tmp_path):
    with pytest.raises(DownloadError):
        FTPDownloader().download("magnet:?xt=abc", tmp_path)


def test_hls_initialization_map_is_refused():
    with pytest.raises(DownloadError, match="initialization maps"):
        parse_playlist(
            '#EXTM3U\n#EXT-X-MAP:URI="init.mp4"\n#EXTINF:4,\nseg.m4s\n#EXT-X-ENDLIST\n',
            "https://media.example.test/list.m3u8",
        )

def test_hls_does_not_confuse_uri_text_with_unencrypted_method():
    with pytest.raises(DownloadError, match="Encrypted"):
        parse_playlist(
            '#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI="METHOD=NONE"\nseg.ts\n#EXT-X-ENDLIST\n',
            "https://media.example.test/list.m3u8",
        )


def test_ftp_download_restarts_partial_without_remote_validator(monkeypatch, tmp_path):
    from krb_downloader.protocols import ftp as ftp_module

    class FakeFTP:
        def connect(self, host, port, timeout):
            self.connected = (host, port, timeout)

        def login(self, user, password):
            self.logged_in = (user, password)

        def size(self, remote_path):
            return 4

        def retrbinary(self, command, callback, blocksize):
            self.request = (command, blocksize)
            callback(b"data")

        def quit(self):
            pass

        def close(self):
            pass

    monkeypatch.setattr(ftp_module.ftplib, "FTP", FakeFTP)
    partial = tmp_path / "file.bin.part"
    partial.write_bytes(b"stale")
    result = FTPDownloader().download(
        "ftp://example.test/file.bin", tmp_path, allow_plaintext=True
    )
    assert result.read_bytes() == b"data"


def test_hls_rejects_segment_credentials():
    with pytest.raises(DownloadError, match="credential-free"):
        parse_playlist(
            '#EXTM3U\n#EXTINF:4,\nhttps://user:secret@media.example.test/seg.ts\n#EXT-X-ENDLIST\n',
            "https://media.example.test/list.m3u8",
        )

def test_hls_rejects_credential_bearing_segment_urls():
    with pytest.raises(DownloadError, match="credential-free"):
        parse_playlist(
            "#EXTM3U\n#EXTINF:4,\nhttps://user:secret@media.example.test/seg.ts"
            "\n#EXT-X-ENDLIST\n",
            "https://media.example.test/list.m3u8",
        )


def test_hls_playlist_segment_count_is_bounded():
    from krb_downloader.protocols.hls import MAX_SEGMENTS

    playlist = "#EXTM3U\n" + "".join(
        f"#EXTINF:1,\nsegment-{index}.ts\n"
        for index in range(MAX_SEGMENTS + 1)
    ) + "#EXT-X-ENDLIST\n"
    with pytest.raises(DownloadError, match="limited"):
        parse_playlist(playlist, "https://media.example.test/list.m3u8")


def test_hls_rejects_credential_bearing_playlist_base_url():
    with pytest.raises(DownloadError, match="credential-free"):
        parse_playlist(
            "#EXTM3U\n#EXTINF:4,\nsegment.ts\n#EXT-X-ENDLIST\n",
            "https://user:secret@media.example.test/list.m3u8",
        )

def test_ftp_conflict_skip_does_not_connect(tmp_path):
    existing = tmp_path / "file.bin"
    existing.write_bytes(b"keep")
    result = FTPDownloader().download(
        "ftp://example.test/file.bin", tmp_path,
        allow_plaintext=True, conflict="skip",
    )
    assert result == existing
    assert result.read_bytes() == b"keep"


def test_hls_rejects_fragmented_segment_urls():
    with pytest.raises(DownloadError, match="credential-free"):
        parse_playlist(
            "#EXTM3U\n#EXTINF:4,\nsegment.ts#fragment\n#EXT-X-ENDLIST\n",
            "https://media.example.test/list.m3u8",
        )

def test_https_hls_playlist_rejects_http_segments():
    with pytest.raises(DownloadError, match="insecure"):
        parse_playlist(
            "#EXTM3U\n#EXTINF:4,\nhttp://media.example.test/segment.ts\n#EXT-X-ENDLIST\n",
            "https://media.example.test/list.m3u8",
        )

def test_hls_downloads_local_finite_media_playlist(server, tmp_path):
    result = HLSDownloader().download(server + "/playlist.m3u8", tmp_path)
    assert result.name == "playlist.ts"
    assert result.read_bytes() == PAYLOAD

def test_ftp_transfer_uses_local_fake_and_checks_size(monkeypatch, tmp_path):
    from conftest import PAYLOAD
    from krb_downloader.protocols import ftp as ftp_module

    class FakeFTP:
        def connect(self, host, port, timeout):
            assert host == "ftp.example.test"
            assert port == 21

        def login(self, user, password):
            assert user == "anonymous"

        def size(self, path):
            return len(PAYLOAD)

        def retrbinary(self, command, callback, blocksize):
            assert command == "RETR /file.bin"
            callback(PAYLOAD)

        def quit(self):
            pass

        def close(self):
            pass

    monkeypatch.setattr(ftp_module.ftplib, "FTP", FakeFTP)
    result = FTPDownloader().download(
        "ftp://ftp.example.test/file.bin", tmp_path, allow_plaintext=True
    )
    assert result.read_bytes() == PAYLOAD


def test_ftps_uses_verified_tls_and_protected_data_channel(monkeypatch, tmp_path):
    import ssl

    from conftest import PAYLOAD
    from krb_downloader.protocols import ftp as ftp_module

    class FakeFTPS:
        def __init__(self, context):
            assert context.verify_mode == ssl.CERT_REQUIRED
            assert context.check_hostname is True
            self.protected = False

        def connect(self, host, port, timeout):
            pass

        def login(self, user, password):
            pass

        def prot_p(self):
            self.protected = True

        def size(self, path):
            return len(PAYLOAD)

        def retrbinary(self, command, callback, blocksize):
            assert self.protected
            callback(PAYLOAD)

        def quit(self):
            pass

        def close(self):
            pass

    monkeypatch.setattr(ftp_module.ftplib, "FTP_TLS", FakeFTPS)
    result = FTPDownloader().download("ftps://ftp.example.test/file.bin", tmp_path)
    assert result.read_bytes() == PAYLOAD


def test_ftp_plaintext_requires_explicit_opt_in():
    with pytest.raises(DownloadError, match="unencrypted"):
        FTPDownloader().download("ftp://ftp.example.test/file.bin", ".")

def test_hls_rejects_encoded_playlist_or_segment_responses(server, tmp_path):
    with pytest.raises(DownloadError, match="Encoded HLS responses"):
        HLSDownloader().download(server + "/encoded", tmp_path)
