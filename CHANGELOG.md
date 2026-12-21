# Release notes

## 0.5.0-beta.2

- Update the desktop interface framework while retaining accessibility support.
- Update pairing and identity dependencies to curve25519-dalek 5.1.0. The pairing library is pinned to spake2 0.5.0-pre.0.
- Update CLI progress reporting to indicatif 0.18 and remove number_prefix.
- Increment the Android version code to 8 so the release-signed beta.1 can update in place.

## 0.5.0 beta candidate

- Pair by QR or four digits and share in either direction over the same connection.
- Cancel a pending or active transfer without disconnecting when both apps support it.
- Tune parallel streams and block sizes with local device-pair history.
- Prepare Windows folders as ZIP files with concurrent reads and progress in bytes.
- Check available storage on incoming offers. Resumes can require less space than the full size.
- Install from a verified dist/v2 Windows payload and preserve the previous GUI on upgrade.
- Android build 7 targets API 36, accounts for system bars and disables backup.

### Known limits

Use trusted networks and non-sensitive test files. Keep both apps open and retain originals until verification. Network changes can interrupt pairing or transfers. Discovery can fail on isolated guest networks. Wi-Fi Direct depends on device and driver support. Folder preparation needs temporary disk space. Android supports individual file selections and receiving ZIPs. Older versions may require pairing again. Update both devices. There is no background updater.

The local preview APK uses a debug key. A different signing identity may require uninstalling it first. Back up downloads and app-specific files. Local test packages have no public release endorsement.
