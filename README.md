# KRB DOWNLOADER

Created and maintained by Khemraj Bhattarai

**Paste a link, press one button, watch it fly.**

A privacy-first general-purpose download manager. The repository currently implements direct HTTP/HTTPS downloads, a bounded queue, a Nepali-first desktop UI, optional FTP/verified FTPS, finite unencrypted HLS, user-initiated browser link handoff and packaging for Windows (installer), macOS (unsigned app) and Linux (tar.gz bundle). Web, Android and iOS apps are planned; see the platform table in [progress](docs/PROGRESS.md).

KRB · Khemraj Bhattarai — Khemraj73@gmail.com

> **Disclaimer:** Provided “as is”, without warranty. This software does not host, index, or provide content. Users are responsible for what they download and must respect copyright, licences, and site terms.

## Project status

Pre-release development. The application is not yet v1.0 or Windows-release-ready. Automated CI must pass on the current commit, and Windows clean-VM, real-browser, accessibility, licence and security reviews remain release gates. See [progress](docs/PROGRESS.md), the [master plan](docs/MASTER_PLAN.md), the [v1.0 release checklist](docs/RELEASE_CHECKLIST.md) and the [Nepali quick start](QUICK_START.ne.md).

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

Windows executable and installer build (Inno Setup 6 is needed for the installer):

```bat
build.bat
```


## Portable mode

To keep settings and history beside a portable copy, create an empty file named `portable.flag` next to `KRB DOWNLOADER.exe`. The app will store its `data/` directory beside the executable. Use this only in a user-writable folder (such as a USB drive or your Downloads folder), not under Program Files. Without this marker, settings and history stay in the normal per-user application-data directory.

## Desktop features

The desktop app includes a first-run disclaimer/folder setup, Nepali/English/Hindi language selection, dark/light themes, queue controls, progress graph, local history, configurable concurrency and global speed limit, local start/stop schedule, About dialog, and optional clipboard confirmation. Browser handoff is opt-in and only sends a link the user explicitly selects from a context menu.

## Privacy and safety

- No telemetry or analytics; download history/settings remain local.
- TLS verification is enabled by default.
- No torrents, site extractors, scraping, DRM circumvention, login/paywall/captcha bypass or rate-limit bypass.
- Encrypted/DRM, live and unsupported HLS playlists are refused. FTP transfers restart rather than resume when no stable remote validator is available. Plain FTP is disabled unless explicitly enabled by the caller because it is unencrypted; FTPS verifies certificates.
- Downloaded files are never executed automatically.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), the [contributor starter tasks](docs/GOOD_FIRST_ISSUES.md), and the [translation guide](docs/TRANSLATING.md). Please report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

## Contact

Khemraj Bhattarai — Khemraj73@gmail.com
