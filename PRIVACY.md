# Privacy

Local-first: no telemetry, analytics, advertising, account or data collection. Phase 1 stores state beside the output file. Update checking is not implemented and must remain opt-in/off by default.

Network requests go only to URLs explicitly supplied by the user. The application sends `KRB-DOWNLOADER/<version>`; TLS verification is enabled. Credentials/cookies must never be written in plaintext to settings or logs.

See SECURITY.md for private vulnerability reporting.
