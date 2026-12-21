# Security Policy

[Beta dependency review](docs/DEPENDENCIES.md)

## Preview boundaries

Use trusted networks and non-sensitive files for this preview. Direct v2 uses SPAKE2 with the four-digit code or QR token and AES-128-GCM for control records and file data. BLAKE3 checks individual uncompressed blocks. Older builds are incompatible. Keep codes and Direct QR images private. Network credentials remain valid while the group is active. Invitations rotate after five minutes waiting or five unsuccessful exchanges. Verify the peer and approve each batch. Names are self-reported, discovery metadata is visible and interrupted files may persist locally. See [limitations and tests](docs/V2-UPGRADE.md).

The experimental CLI and alternative desktop code have separate transports and defaults. Their TLS features do not protect the two sharing methods described here. The public v0.5.0-beta.1 Android APK uses the permanent release key. Local debug builds use a different signing identity. Never publish signing keys, local identity keys, session data or user history. Test resource limits, storage permissions, interrupted transfers and authenticated encryption before public release.

## Reporting a Vulnerability

Please do **not** open a public GitHub issue for security vulnerabilities.
Instead, use [GitHub Private Vulnerability Reporting](https://github.com/zeelvaghasiya89-1/Zestdeck/security/advisories/new) in the repository's *Security* tab with:
1. Affected component (`zest-direct`, `zest-protocol`, `zest-crypto`, `zest-storage`, `zest-transfer`, `zest-gui`, `zest-android`).
2. Steps to reproduce or proof-of-concept.
3. Impact assessment.

If private reporting is unavailable, ask a maintainer for a private contact without posting details of the vulnerability. Do not include live pairing secrets, credentials or personal files.
