# UX guidelines

One obvious action: paste a link and start. Nepali is the default; English and Hindi are available. Use plain language, visible progress, truthful speed/ETA and accessible contrast.

- All network work runs in worker threads; the UI polls thread-safe events.
- Keyboard shortcuts: Ctrl+N opens Add URL; Ctrl+Q exits.
- Clipboard monitoring is opt-in and off by default. When enabled, only a newly copied HTTP/HTTPS URL triggers a confirmation prompt; it is never downloaded silently.
- Theme and language changes are available without restarting the app.
- The settings dialog exposes download folder, maximum concurrent downloads, global speed limit and local start/stop schedule. Concurrency, speed and schedule changes take effect after restart.
- Schedule values use local YYYY-MM-DD HH:MM time. Stop time prevents new downloads from starting; active downloads continue.
- Browser handoff is opt-in and only accepts a user-selected context-menu link after exact extension-origin pairing.
- Keep unknown totals and ETA honest; never fabricate progress.
- Explain DRM refusal and legal responsibility.
