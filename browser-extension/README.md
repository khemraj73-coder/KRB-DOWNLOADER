# KRB DOWNLOADER browser link handoff

This optional extension adds one context-menu action for a link the user explicitly right-clicks. It does not inspect pages, sniff media, intercept navigation, scrape websites, or target streaming services.

## Chrome and Edge installation

1. Open `chrome://extensions` (Chrome) or `edge://extensions` (Edge).
2. Enable **Developer mode**.
3. Choose **Load unpacked** and select the `browser-extension/` folder.

## Pairing and use

1. Open the extension's Options page and copy the exact **Extension origin** shown there.
2. In KRB DOWNLOADER, choose **Browser link handoff**, paste that origin and choose **Start pairing**.
3. The desktop app starts its authenticated loopback service and copies a fresh pairing token to the clipboard.
4. Return to the extension's Options page, paste the token and save.
5. Right-click an ordinary direct file link and choose **Download link with KRB DOWNLOADER**.

The desktop app allowlists only the exact extension origin copied from the extension's own Options page. A fresh token is generated whenever the desktop handoff is started; pair again after restarting the app or stopping and starting the listener.

The extension has host permission only for `http://127.0.0.1:8765/*`. The desktop listener must bind only to 127.0.0.1, require the bearer token and exact extension-origin allowlist, and reject non-HTTP(S) URLs. The extension does not send data to any remote service.

## Firefox (temporary development install)

Firefox uses a separate manifest because its Manifest V3 background worker model differs from Chromium.

1. Open `about:debugging#/runtime/this-firefox`.
2. Choose **Load Temporary Add-on**.
3. Select `browser-extension/manifest.firefox.json`.
4. Open the extension's Options page and pair it with the desktop app using the steps above.

Temporary add-ons are removed when Firefox restarts. For permanent distribution, package and sign the extension through Mozilla Add-ons. This repository does not claim an AMO-reviewed or signed release.
