# UX guidelines

One obvious action: paste a link and start. Nepali is the default; English and Hindi are available. Use plain language, visible progress, truthful speed/ETA and accessible contrast.

- All network work runs in worker threads; the UI polls thread-safe events.
- Keyboard shortcuts: Ctrl+N opens Add URL; Ctrl+Q exits.
- Clipboard monitoring is opt-in and off by default. When enabled, only a newly copied HTTP/HTTPS URL triggers a confirmation prompt; it is never downloaded silently.
- Theme and language changes are available without restarting the app.
- Keep unknown totals and ETA honest; never fabricate progress.
- Explain DRM refusal and legal responsibility.
