# Manual QA guide (pre-release)

This guide is for a maintainer testing a locally built KRB-DOWNLOADER release candidate.
Automated CI does not replace these checks. Record the exact app version, commit, Windows
edition/build, browser version, test date and result for every section. Do not use personal,
confidential, copyrighted or paid content as a test fixture.

## 1. Prepare a safe test environment

- Use disposable Windows 10 and Windows 11 virtual machines or test PCs.
- Download the CI artifact from the workflow run for the exact candidate commit.
- Verify the artifact download completed and compare the installer with the SHA-256 value
  in `SHA256SUMS.txt` before running it.
- Use a local HTTP test server and a small file you created yourself (for example, a text
  file containing a unique test string).
- Keep a copy of any user data before testing upgrade or uninstall behavior.
- Never test with credentials, signed URLs, private files or third-party content.

## 2. Installer and application smoke tests

For each supported Windows environment:

1. Install as a standard user where supported; record any elevation prompt.
2. Launch the application and confirm the first-run wizard opens without an error.
3. Select a test download folder and complete the first-run flow.
4. Add the local test-file URL and confirm the filename and destination are correct.
5. Start, pause, resume and cancel separate test downloads.
6. Complete a download and compare its bytes or SHA-256 with the original fixture.
7. Close and relaunch the app; confirm history and settings behave as documented.
8. Check that the application never launches or executes a downloaded file.
9. Repeat with a clean install of the next candidate to verify upgrade behavior.
10. Uninstall and record whether user data is retained or removed, matching the documented
    uninstall choice. Confirm no unexpected background process remains.

## 3. UI, locale and accessibility checks

- Check Nepali, English and Hindi text for clipping, missing glyphs and incorrect labels.
- Check Devanagari rendering at 100%, 125%, 150% and 200% display scaling where available.
- Switch dark/light themes and restart the application.
- Use keyboard-only navigation for the main download flow and dialogs.
- Verify focus visibility, logical tab order, readable contrast and useful error messages.
- Resize and maximize the window; confirm controls remain reachable and do not overlap.

## 4. Queue, recovery and performance checks

- Queue several locally hosted files and confirm the configured concurrency limit is respected.
- Pause/resume an active transfer; cancel another; confirm each reaches the correct terminal state.
- Restart the app during an active transfer and verify the documented recovery behavior.
- Test start/stop scheduling and the global speed limit using a controlled local server.
- Confirm progress, speed and ETA do not display misleading negative or impossible values.
- Check that history does not retain query-signed URLs, credentials or authorization headers.

## 5. Browser handoff checks

Only install the extension from the repository's reviewed local build.

- Test Chrome and Edge separately; test Firefox using its temporary extension-loading flow.
- Pair the extension with the running desktop app using the displayed one-time token.
- Send only a user-selected test link from the context menu.
- Confirm the item appears once in the desktop queue and downloads the expected fixture.
- Confirm an unpaired extension, wrong token, wrong origin and malformed URL are rejected.
- Confirm no page scanning, automatic media detection or background browsing interception occurs.
- Review the actual extension permissions before approving distribution.

## 6. FTP, FTPS and HLS interoperability

Use independent test servers under maintainer control and test files created for QA.

- FTP: confirm plaintext FTP is refused unless explicitly enabled; use no real credentials.
- FTPS: confirm certificate validation is enforced and protected data-channel transfer works.
- HLS: test a finite, unencrypted, rights-cleared media playlist only.
- Confirm encrypted/DRM, live, master and unsupported playlist variants fail with clear errors.
- Confirm failed transfers do not leave a misleading completed file.

## 7. Evidence and sign-off record

For each test, record:

| Field | Value |
|---|---|
| App version / commit | |
| OS edition / build | |
| Device or VM | |
| Browser and version | |
| Test date (UTC) | |
| Test case | |
| Result (pass/fail/not run) | |
| Evidence filename (redacted) | |
| Defect / issue link | |
| Tester | |

Screenshots must come from the actual tested application. Redact usernames, local paths,
IP addresses, tokens, credentials and personal data before attaching evidence to a public
issue or release. A failed or unrun required test remains a release blocker.

## 8. Release decision

Do not mark a section complete based on CI alone. Do not publish or tag v1.0 until the
maintainer has reviewed the evidence, resolved critical defects, completed legal/security/
licence review and signed the release checklist.
