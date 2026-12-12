# Security policy

Report vulnerabilities privately to **Khemraj73@gmail.com**. Do not publish exploit details before coordinated disclosure. Include affected version, reproduction steps and impact.

TLS verification is enabled; downloaded files are never executed; filenames are sanitised; state writes are atomic; resume validators are checked. Credential-bearing headers (Authorization, Cookie, Proxy-Authorization, API keys, tokens, passwords and similar) are stripped when a redirect changes origin; harmless headers may remain. No torrent, extractor, DRM bypass, login/paywall/captcha bypass or rate-limit evasion is supported.

The optional browser handoff binds only to 127.0.0.1, requires a fresh bearer token, exact extension-origin allowlisting, a matching Host header, a bounded JSON body and credential-free HTTP/HTTPS URLs. The token remains in memory in the desktop process. Keep the feature disabled unless it is needed and stop the listener after use.

Clipboard monitoring is opt-in and off by default. It never silently starts a download.
