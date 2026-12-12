# KRB DOWNLOADER

Created and maintained by Khemraj Bhattarai

**Paste a link, press one button, watch it fly.**

A privacy-first general-purpose download manager. Direct HTTP/HTTPS downloads are the core; queueing, a Nepali-first desktop UI, optional FTP/FTPS and plain non-DRM HLS are under active development.

> **Disclaimer:** Provided “as is”, without warranty. This software does not host, index, or provide content. Users are responsible for what they download and must respect copyright, licences, and site terms.

## Project status

Pre-release development. The HTTP engine, queue primitives, initial desktop shell, localization and protocol adapters are in progress. The application is not yet v1.0 or Windows-release-ready. See [progress](docs/PROGRESS.md) and the [master plan](docs/MASTER_PLAN.md).

## Install

Python 3.12+:

```bat
install.bat
```

CLI:

```bat
python -m krb_downloader --help
python -m krb_downloader https://example.org/file.zip -o "%USERPROFILE%\\Downloads"
python -m krb_downloader https://example.org/file.zip --sha256 YOUR_SHA256_HEX
python -m krb_downloader https://example.org/file.zip --header "Authorization: Bearer YOUR_TOKEN"
python -m krb_downloader https://example.org/file.zip --proxy http://127.0.0.1:8080
python -m krb_downloader https://media.example.org/list.m3u8 --protocol hls
python -m krb_downloader ftp://files.example.org/file.zip --protocol ftp --allow-plain-ftp
python -m krb_downloader ftps://files.example.org/file.zip
```

Custom headers are used only in memory and are not written to resume state or history. Proxy URLs containing embedded credentials are rejected. Use care when passing header secrets on command lines because the operating system may expose process arguments.

Optional desktop UI:

```bat
python -m pip install -e ".[gui]"
krb-downloader-gui
```

## Portable mode

To keep settings and history beside a portable copy, create an empty file named `portable.flag` next to `KRB DOWNLOADER.exe`. The app will store its `data/` directory beside the executable. Without this marker, settings and history stay in the normal per-user application-data directory.

## Privacy and safety

- No telemetry or analytics; download history/settings remain local.
- TLS verification is enabled by default.
- No torrents, site extractors, scraping, DRM circumvention, login/paywall/captcha bypass or rate-limit bypass.
- Encrypted/DRM, live and unsupported HLS playlists are refused. FTP transfers restart rather than resume when no stable remote validator is available. Plain FTP is disabled unless explicitly enabled by the caller because it is unencrypted; FTPS verifies certificates.
- Downloaded files are never executed automatically.

## Contact

Khemraj Bhattarai — Khemraj73@gmail.com
