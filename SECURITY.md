# Security Policy

## Local-Only & Privacy Guarantees
- `fray` performs **zero telemetry**, **zero analytics**, and **zero cloud inference**. Audio files never leave your machine.
- Remote model weights in `registry/registry.json` are verified against pinned **SHA-256 digests**.
- Release binaries include SHA-256 checksum manifests verified automatically by `install.sh`, `install.ps1`, and `fray update`.

## Reporting a Vulnerability
If you discover a security issue (such as unsafe subprocess quoting in `yt-dlp`/`ffmpeg` invocations, checksum bypasses, or path traversal on downloaded filenames), please open a private security advisory on GitHub or contact the maintainer directly before public disclosure.
