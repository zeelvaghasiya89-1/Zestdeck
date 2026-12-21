# Windows and Android 0.5.0 beta candidate

Windows displays a QR and supports four-digit codes. Android supports QR display, scanning and codes. Each device can send and receive in one session. See [testing and limits](SHARING.md).

## Archived platform notes from earlier builds

# Platform status

ZestDeck aims to make offline transfers work across computers and phones without accounts, ads or a paid service. The first interoperability target is a shared LAN including a phone hotspot.

## Current surface

- The Windows app uses egui with Rust discovery and transfers. Android uses a Java activity with native NSD and a packaged ARM64 Rust worker. Both advertise the dynamic port as the direct TXT attribute on _zestdeck._tcp.local. Received files go to Downloads/ZestDeck. The Android history lasts for the current session.
- Nearby streams over one TCP connection after a bounded offer and explicit consent. New senders add batch_receipt to the offer. Reply 3 enables one final receipt after all files have been verified. Reply 1 selects the original per-file acknowledgements. Reply 0 declines. A successful receipt is 2. Names are leaf names and duplicates receive a suffix. The shared engine is in crates/zest-direct.
- Android's worker uses private control pipes. Each app-mode approval has a request number so late answers cannot approve a subsequent offer. Android content URIs stay on the Java side. The QR renderer also uses the Rust worker.
- Share by link runs a separate temporary HTTP room with a 32-character random hex token. The token is never advertised. GET / serves the guest page. GET /download serves the first shared file. Rust uses /download/{id} and Android uses /download?id=N for individual files. POST /upload takes a URL-encoded name and a file body with Content-Length.
- Two Windows computers or two Android phones use the same protocol. Two independent devices of either kind have yet to be tested. There is no iOS binary. Browser guests can join from other platforms. No third-party protocol compatibility is claimed.

See [the interface review](SHARING.md) for measured timings and device coverage.

## Verification

Run cargo test --workspace --locked. For a Rust and Java interoperability check, use a JDK and the release CLI. Replace the IP with the test computer's private IPv4 address. The test opens a temporary LAN listener and uses generated data.

```powershell
javac --release 11 -d target/room-test apps/zest-android/src/org/zestdeck/app/DropDownload.java apps/zest-android/tests/RoomTest.java
java -cp target/room-test org.zestdeck.app.RoomTest target/release/zest.exe [local IP]
```

The JVM test covers a 4 MiB file, collision naming, truncated streams and a return upload. It cannot validate Android scoped storage, hotspot routing, WebView picker behavior or live mDNS.

## Next milestones

1. Test same-platform peers and additional hotspot configurations, including storage limits, background transfers and recovery after network changes.
2. Add authenticated encryption and trusted-device pairing, then test cancellation and resume across platforms.
3. Validate native iOS, macOS and Linux clients, signed packages and reproducible release workflows.
