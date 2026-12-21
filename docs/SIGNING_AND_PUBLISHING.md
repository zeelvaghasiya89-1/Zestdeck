# Preparing a public release

1. Start with a clean source checkout. Review files and history for local data, private keys, real pairing codes, device logs and credentials. Keep the debug keystore local.
2. Confirm rights to distribute application artwork and review [third-party notices](../NOTICE.md). Collect license files for the dependencies shipped in each binary.
3. Enable private vulnerability reporting on the public repository. Confirm the reporting instructions in SECURITY.md work before announcing it.
4. Follow [the build guide](../README.md#build) from a fresh checkout. Run workspace tests, test both transfer directions on trusted hardware, verify hashes and test cancellation and ZIP extraction.
5. Update versions and release notes. The tag workflow creates CI artifacts. It does not sign or publish a production release. Sign distribution binaries with separately managed signing keys and recompute checksums after signing. Never use the Android debug signature as a production identity.
6. Review any packaging templates before use. Replace example repository URLs, versions, package IDs and checksum placeholders with verified values. Publish only after a maintainer reviews the exact artifacts.
