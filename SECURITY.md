# Security Policy

## Supported Versions

Security fixes are applied to the latest stable release series on `main`.

| Version | Supported |
| --- | --- |
| 2.3.x | Yes (in development) |
| 2.2.x | Latest published release |
| < 2.2.0 | Upgrade recommended |

## Security Controls

Wallpapers enforces the following defensive measures:

- **Transport security:** All network traffic (provider APIs, previews, image downloads, and GitHub release checks) requires HTTPS both before and after redirects. TLS certificate verification uses `rustls` with `webpki-roots`.
- **Host allowlisting:** Provider adapters validate download and page URLs against explicit HTTPS host allowlists before fetching or opening links in the browser (`platform::open_page` enforces HTTPS, non-empty host, no credentials, and no control characters).
- **Bounded I/O & image decoding:** API responses are capped at 3 MiB (40 MiB stream-filtered for historical Bing indexes), previews at 6 MiB / 5 megapixels, full image downloads at 64 MiB with magic-byte, EOF-marker, header-dimension, and `Content-Length` checks, and local image conversions at 64 megapixels.
- **File safety:** Atomic temp-file writes (`tempfile::NamedTempFile::persist` / `persist_noclobber`) prevent partial files. Opt-in expiration verifies directory type, regular-file type (no symlinks), ownership flag, 64-char SHA-256 content hash, modification timestamp, and favorite exclusions before deleting any file.
- **Least-privilege execution:** Runs strictly as the signed-in user without administrator or root privileges. Scheduled jobs use Windows `LeastPrivilege` interactive tasks or Linux user-level transient `systemd-run` timers.
- **Safe updates:** The in-app updater only fetches stable releases from `arjsr33/wallpapers`, verifies exact file size, GitHub SHA-256 digest, and (when present) the release `SHA256SUMS` manifest, and **never** automatically executes a downloaded installer.

## Reporting a Vulnerability

If you discover a security issue, please report it privately via GitHub Security Advisories on `https://github.com/arjsr33/wallpapers/security/advisories/new` (or open a minimal issue requesting a private channel if advisories are unavailable).

Please include:
- Affected version and operating system
- Reproduction steps using isolated test inputs
- Expected vs. actual security impact

Do not test vulnerabilities against third-party photo providers or other users' devices.
