# Privacy

Local-first: no telemetry, analytics, advertising, account or data collection. Download state is stored beside the output file; settings and download history are stored locally in the user's application-data directory. Resume state stores URL and request-header fingerprints rather than raw URLs or header values. URLs containing query strings, fragments or embedded credentials are not saved in download history, and older such history entries are purged when read.

Clipboard monitoring is optional and off by default. When enabled, the app checks the local clipboard for HTTP/HTTPS URLs and asks before adding a download. It does not silently download clipboard contents.

Browser handoff is optional and off by default. When the user starts pairing, the app binds only to 127.0.0.1, requires a fresh in-memory bearer token and an exact browser-extension origin, and accepts only user-selected HTTP/HTTPS links. The token is not written to app settings; it is copied to the clipboard for the user to paste into the extension. The browser extension stores it in local extension storage. Stop handoff when it is not needed.

Network requests go to URLs explicitly supplied by the user or selected through the browser context menu. The application sends `KRB-DOWNLOADER/<version>`; TLS verification is enabled. Credential-bearing headers (including Authorization, Cookie, Proxy-Authorization, API keys and tokens) are not forwarded across cross-origin redirects. Credentials/cookies must never be written in plaintext to settings or logs. Update checking remains opt-in/off by default.

See SECURITY.md for private vulnerability reporting.
