# ZestDeck 0.5.0 beta checklist

This candidate is for testing with synthetic files on a trusted network. Do not publish the local debug APK. No store or repository publication is automated.

## Device test status

| Device pair | Evidence | Status |
| --- | --- | --- |
| Windows and Windows | Project owner confirmed testing. No per-run measurements supplied. | Tested |
| Android and Android | Project owner confirmed testing. No per-run measurements supplied. | Tested |
| Windows and Android | A physical Android phone exchanged a 512 MiB test file with the Windows Rust test peer in both directions. All four SHA-256 checks matched. | Verified on hotspot and Direct |

One measured round trip per route on 5 GHz gave 36.3 MB/s to Android and 32.9 MB/s back on the hotspot, and 27.7 MB/s to Android and 33.2 MB/s back over Wi-Fi Direct. The Direct peer excluded USB tethering. These results do not establish a minimum speed. Windows desktop button automation was unavailable for these runs. The owner separately sent a 3.41 GB file from the Windows app and its history recorded Verified.

## Local evidence

- Windows workspace tests passed, including transfer session, storage and cancellation checks.
- Release tests also exercised the optional 30-configuration transfer matrix, throughput benchmark and project-folder ZIP loopback. Treat loopback timing as a software test only.
- Android 15 x86_64 emulator and a Windows Rust peer exchanged a 16 MiB plus 15 byte synthetic file and an eight-byte note in one session through ADB forwarding. The file hash and note bytes matched.
- Portable installer tests cover stale source selection, upgrade, repeat install, rollback copy, checksum mismatch and preserving unrelated files. Exercise real shell integration on a disposable account before release.

For an optional ZIP64 test on a machine with at least 19 GiB free on the temporary volume, set ZEST_TEST_ZIP64=1 and run cargo test --release --locked -p zest-gui project_transfer -- --ignored --nocapture. Clear the variable afterward. The generated file is compressible and intended for correctness checks only.

## Owner and tester checks before public downloads

1. Establish an owner for the repository and a private security reporting channel. Review the source export, dependency inventories, artwork rights and privacy notice. Resolve remaining license review entries. Run the hosted build and security checks on the exact commit.
2. Build with the intended signing credentials on a clean machine. Keep credentials out of the repository and chat. Record the certificate fingerprints and secure backups. Use matching release builds for the device checks below.
3. The baseline device matrix above is complete. Smoke-test the final signed builds and use the following regression matrix for future changes. Record OS, device, build hash, network, dimensions of the batch, duration, median MB/s, verification result and any failure. Remove pairing and network secrets from reports.

| Pair | Methods | Required checks |
| --- | --- | --- |
| PC and PC | Four digits | Shared LAN, approve, decline, cancel, retry and disconnect |
| PC and Android | Scan PC QR and use code | Hotspot, router, Direct hosting on each supported side |
| Android and Android | Scan each QR and use code | Shared Wi-Fi, Direct where supported, share sheet and downloads |

4. Use empty files, duplicates, long Unicode names, 512 items, mixed folders with empty directories, a file larger than 4 GiB and 10 or 50 GB only where space permits. Keep originals. Compare SHA-256 and extract the received ZIP. Test full storage, revoked permissions, locking, backgrounding, lost Wi-Fi and resuming. No unverified file should be reported as complete. Repeat speed tests three times per direction with incompressible files.
5. Test installation, upgrade and removal in a clean Windows user account. Check Start, Desktop and Explorer integration, backup and local history. Verify camera and Nearby permission denial on Android and test older supported versions. Check 16 KiB page-size hardware or emulator. Smoke-test the signed package again.
6. Block publication for file corruption, unintended access, reproducible crashes, broken upgrade or unreviewed critical advisories. Publish verified checksums next to reviewed artifacts. Publish the actual privacy and support contacts. Offer manual updates using the same signing identity. Store publication and automatic updates are separate work.

## Manual build and signing

Use PowerShell 7 in the repository root. See README.md for prerequisites. Run ./Test-Installer.ps1 and ./Package-Windows.ps1 for an unsigned test ZIP. For an authenticated build use ./Package-Windows.ps1 -CertificateThumbprint YOUR_THUMBPRINT -TimestampServer YOUR_PROVIDER_URL with your certificate installed in the current user's personal certificate store. Verify the signer and timestamp independently.

Run ./Package-Android.ps1 for a test ZIP. To build a signed ARM64 APK set ZEST_KEYSTORE to the external release keystore path and ZEST_ALIAS to its release alias. Inject ZEST_STORE_PASS and ZEST_KEY_PASS using a private build environment. Run ./Package-Android.ps1 -Release using the full NDK. Remove secrets from the environment afterward. The script produces a direct-install APK. Google Play bundle creation and Play Console setup are separate. Never publish debug-test-only files.

The candidate workflow builds testing artifacts only. On each release increment Android versionCode, align versionName and Cargo workspace version and refresh the UI label, changelog, checksums and evidence.
