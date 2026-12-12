# KRB DOWNLOADER browser link handoff

This optional extension adds one context-menu action for a link the user explicitly right-clicks. It does not inspect pages, sniff media, intercept navigation, scrape websites, or target streaming services.

## Pairing

1. Open KRB DOWNLOADER and choose **Browser link handoff**.
2. Enter the extension's exact origin (for Chromium, copy its ID from the extension details page) and choose **Start pairing**.
3. The desktop app starts its authenticated loopback service and copies a fresh pairing token to the clipboard.
3. Open the extension's Options page and save the token.
4. In the desktop app, allowlist this extension's exact origin (for Chromium: `chrome-extension://<extension-id>`).
5. Right-click an ordinary direct file link and choose **Download link with KRB DOWNLOADER**.

The extension has host permission only for `http://127.0.0.1:8765/*`. The desktop listener must bind only to 127.0.0.1, require the bearer token and exact extension-origin allowlist, and reject non-HTTP(S) URLs. The extension does not send data to any remote service.

The extension and desktop handoff are optional and should remain disabled until the user pairs them. A fresh token is generated whenever the desktop handoff is started; pair again after restarting the desktop app or stopping and starting the listener.


## Firefox (temporary development install)

Firefox uses a separate manifest because its Manifest V3 background worker model differs from Chromium.

1. Open `about:debugging#/runtime/this-firefox`.
2. Choose **Load Temporary Add-on**.
3. Select `browser-extension/manifest.firefox.json`.
4. Open the extension's options page and pair it with the desktop app.
5. Copy the exact `moz-extension://…` origin from the extension details and enter it in the desktop pairing dialog.

Temporary add-ons are removed when Firefox restarts. For permanent distribution, package and sign the extension through Mozilla Add-ons. This repository does not claim an AMO-reviewed or signed release.
