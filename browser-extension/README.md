# KRB DOWNLOADER browser link handoff

This optional extension adds one context-menu action for a link the user explicitly right-clicks. It does not inspect pages, sniff media, intercept navigation, scrape websites, or target streaming services.

## Pairing

1. Start the desktop application's authenticated loopback handoff service.
2. Copy the pairing token from the desktop app.
3. Open the extension's Options page and save the token.
4. In the desktop app, allowlist this extension's exact origin (for Chromium: `chrome-extension://<extension-id>`).
5. Right-click an ordinary direct file link and choose **Download link with KRB DOWNLOADER**.

The extension has host permission only for `http://127.0.0.1:8765/*`. The desktop listener must bind only to 127.0.0.1, require the bearer token and exact extension-origin allowlist, and reject non-HTTP(S) URLs. The extension does not send data to any remote service.

The extension and desktop handoff are optional and should remain disabled until the user pairs them.
