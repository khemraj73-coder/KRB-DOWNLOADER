# Legal and compliance

## Mandatory requirements
- No torrent/magnet, yt-dlp, site extractors/scrapers, website-specific code or streaming-service targeting.
- No Widevine/PlayReady/FairPlay or other DRM circumvention. Refuse DRM streams.
- No paywall, login, captcha or rate-limit bypass. Respect Retry-After and HTTP 429.
- Default 8 segments; truthful `KRB-DOWNLOADER/<version>` User-Agent.
- Original brand/design; no copied product names, logos, icons, layouts or text; no affiliation claims.
- Dependencies/assets only MIT, BSD, Apache-2.0, PSF, ISC or OFL; no GPL/LGPL bundles. Maintain notices and CI check.
- No telemetry/analytics/data collection. Updates opt-in and off by default.
- TLS verification on; never execute downloads; no plaintext password storage.
- README, first-run and About disclaimers: as-is/no warranty; no hosting/indexing/providing content; user responsible for downloads and copyright/licence/site terms.
- Tests/docs use localhost and generated/public-domain samples only.

## Human review before release
- Trademark search/clearance for “KRB DOWNLOADER”.
- Verify all direct/transitive dependency, font and icon licences/notices per release.
- Review privacy/security and OS credential-store behaviour.
- Legal review of disclaimers, jurisdictions and extension permissions.
- Verify installer metadata/signing and Windows distribution implications.
- Confirm no prohibited access/bypass functionality is introduced.
