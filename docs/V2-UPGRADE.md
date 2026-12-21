# Direct v2 upgrade

Use matching builds on both ends. The Windows preview and Android 0.5.0 use ZP03 and ZDF2. No automatic downgrade to older plaintext transfers. The older desktop, CLI and browser experiments are separate.

## Adaptive transfers

Update both endpoints to enable tuning. A new sender includes a random installation ID in the encrypted offer. Once approved, the receiver chooses a stream count and block size and sends them with the encrypted resume mask. A peer without this extension uses the original layout. A nonstandard resume mask ends with ZDC1 and the original little-endian block size. Re-pair with matching builds for resume.

Each receiver keeps transfer-tuning.json in application data. It groups the sender ID and local control network prefix (/24 IPv4 or /64 IPv6) into a hashed key. Opposite directions learn independently. A changed data route on the same control subnet may reuse measurements. The file stores an installation ID, configuration scores and counters. Deleting it with the app closed resets that installation's learning and identity for tuning.

- Below 4 MiB the apps reuse the control connection. Below 32 MiB they use 512 KiB blocks and up to three streams.
- For 32 MiB through 128 GiB, the first six qualifying transfers try 6, 4, 8, 3, 2 and 1 streams with 2 MiB blocks. The next four try 1 MiB, 4 MiB, 512 KiB and 256 KiB blocks at the current winning width. Larger batches use the original settings.
- Scores use verified receiver payload bytes per second. The timer excludes approval, setup and publishing. Failed, resumed and LZ4-compressed transfers do not train the scores. After initial exploration, the receiver favors the fastest smoothed result and tries a combination every eighth observation. Old observations decay. No separate tuning payload is sent.
- The Speed page shows the most recent transfer's stream count, block size and MB/s. The sender times through receipt. Each endpoint reports the share of summed worker time spent on file operations, socket calls, AES-GCM, BLAKE3 and LZ4. These are estimates. Socket waits include peer delays, file operations include OS cache effects and CPU work is elapsed time in the measured functions. They cannot isolate Wi-Fi from every other source of delay.
- Each lane keeps reusable plaintext and compression buffers. Desktop builds use ring for AES-128-GCM and the native BLAKE3 build. Android retains the RustCrypto backend and portable BLAKE3. The compatibility test compares ciphertext and tags from both implementations on the build host.

Run `cargo test -p zest-direct --release --locked -- --ignored --nocapture` for all 30 encrypted loopback combinations and four 128 MiB paired transfers. Every received file is compared with its source. These tests include local storage and OS caching. Measure phone throughput separately on the target network.

### Windows loopback measurements

The original fixed build measured 126.66–152.47 MB/s in one set of four 128 MiB transfers. An early optimized run reached 831.61–906.35 MB/s. A repeat during compilation fell to 95.15–150.38 MB/s. After the build, three separate runs of the pairing benchmark measured the following decimal MB/s from approval to receipt.

| Run | Six streams A → B | Six streams B → A | Four streams A → B | Four streams B → A |
| --- | ---: | ---: | ---: | ---: |
| 1 | 124.83 | 375.44 | 531.02 | 179.53 |
| 2 | 160.20 | 101.40 | 464.83 | 585.53 |
| 3 | 135.46 | 184.21 | 120.49 | 418.25 |

The median across the last twelve transfers was 181.87 MB/s. The order was fixed and both peers shared one PC. The spread prevents attributing a specific speedup to any individual change. All 30 worker configurations passed the separate file comparison test. No physical hotspot or Wi-Fi Direct test was performed with these builds.

## Pairing and limits

- Use a common LAN and scan a ZD2 QR with Android or select the other device and enter its four digits. Confirm the displayed peer and each batch. Keep both apps in the foreground.
- For a separate network select **Speed → Start hosting** on Windows or **Speed → Host 5 GHz Wi-Fi Direct** on Android 10+. Scan the resulting ZD3 code from Android and approve the system Wi-Fi dialog. The QR contains temporary network credentials and a pairing secret. Keep it private. Disconnect or stop hosting in Speed when finished.
- The Windows publisher enables autonomous group ownership and legacy clients. Its API exposes no band or channel-width selector. Android requests 5 GHz using the SDK constant GROUP_OWNER_BAND_5GHZ. Neither path guarantees a particular width or link speed. See [Windows advertisement properties](https://learn.microsoft.com/en-us/uwp/api/windows.devices.wifidirect.wifidirectadvertisement) and [Android local Wi-Fi requests](https://developer.android.com/develop/connectivity/wifi/wifi-bootstrap).
- Address selection gives matching USB network and Ethernet interfaces precedence over P2P, then ordinary WLAN. It uses interface names, Windows adapter descriptions and matching subnets. It does not switch a station to 5 GHz or change system route metrics. Android before API 34 may resolve a single mDNS address. Guest isolation and firewalls can block discovery or data sockets.
- A batch is limited to 512 named files and 1 TiB. Use seekable local files with known sizes. Cloud-only pipe providers may fail. Android 10+ publishes verified downloads in Download/ZestDeck. Android 8–9 use app-specific external Downloads/ZestDeck. The desktop uses the existing receive directory.
- On a detected network interruption the receiver records verified block bits in a .zestpart file. Re-pair and re-offer the same file list in order from the same sender name. Both sides re-read those ranges to check a digest before skipping them. Changed content forces a full resend. Resume costs local reads and is not crash recovery. Peers advertising cancel1 in the encrypted handshake can withdraw offers and cancel active batches in either direction. Cancellation closes only dedicated data sockets. Sub-4 MiB frames on the shared connection drain before the decision. Both sides exchange authenticated decisions before publishing. Cancelled transfers discard incomplete data and retain pairing. Real connection failures can still require re-pairing. With older peers, stopping ends the connection. There is no automatic cleanup schedule for abandoned desktop partials.
- AES-GCM authenticates the fixed 64-byte header and payload. Each batch has a separate key, even on the same connection. Data nonces contain direction, file ID and global block index. End markers and packed blocks reserve distinct IDs. Control records use a separate key and directional sequence numbers. Pairing uses SPAKE2, and names remain self-reported. IPs, discovery data, lengths and timing remain observable. This preview has not had an independent security review.

## Rebuild in PowerShell from the repository root

Use stable Rust, Visual Studio C++ build tools, a JDK supporting Java 11, SDK platform android-37.0, build tools 36.0.0 and a Windows Android NDK. Set JAVA_HOME, ANDROID_HOME and ANDROID_NDK_HOME to your installations. ZXing is checksum-verified by the script.

~~~powershell
cargo check --workspace --locked
cargo test --workspace --locked
cargo build --release --locked -p zest-gui
New-Item -ItemType Directory -Force dist/v2
Copy-Item -LiteralPath target/release/ZestDeck.exe -Destination dist/v2/ZestDeck.exe
rustup target add aarch64-linux-android
./apps/zest-android/build-apk.ps1
# Optional dual ABI APK including the emulator
rustup target add x86_64-linux-android
./apps/zest-android/build-apk.ps1 -Emulator
cargo test -p zest-direct --release --locked --test pairing rate -- --ignored --nocapture
~~~

## File inventory

Paths in each row are relative to the directory in the heading.

### Root and packaging

- Cargo.lock resolves the new engine, JNI, crypto and Windows dependencies.
- .github/workflows/ci.yml adds a Windows Android build job.
- README.md, SECURITY.md and docs/SHARING.md describe the new defaults, security boundary and historical benchmark scope. docs/V2-UPGRADE.md is this report.
- dist/v2/ZestDeck.exe and dist/v2/ZestDeck.apk are portable Windows and dual-ABI Android builds. ZestDeck.apk.idsig is the Android signing sidecar. SHA256SUMS.txt records artifact hashes. Generated caches, test logs and temporary signing/build outputs are excluded from this source inventory.

### crates/zest-crypto

- Cargo.toml, src/lib.rs and src/error.rs gate desktop identity dependencies so the Android engine can use SPAKE2 independently.
- src/identity.rs, src/sas.rs and src/spake2_pairing.rs received formatting only.

### crates/zest-direct

- Cargo.toml and src/lib.rs expose rlib and cdylib, validate offers and keep the streaming helper. Removed src/main.rs, the pipe worker.
- src/socket_tune.rs requests 4 MiB buffers and TCP_NODELAY on listeners and connections. OS limits can reduce actual buffers.
- src/io_positional.rs implements positioned reads, writes, allocation and Android descriptor ownership.
- src/frame.rs implements header encoding, compression bypass and sampling, authenticated encryption and BLAKE3-128 checks.
- src/parallel.rs plans packed arenas and ordinary blocks, schedules one to eight lanes, validates offsets, writes verified ranges and tracks completion.
- src/stage.rs handles preallocation, partials, verified publication and name collisions.
- src/session.rs handles pairing, encrypted control records, key separation, approval, cancellation, progress, resume and receipts.
- src/jni_bridge.rs exposes native sessions, commands, descriptors, events and QR generation.
- tests/pairing.rs covers paired operations, cancellation and a separate random-data benchmark. examples/emulator.rs drives an ADB-forwarded test session on localhost port 39521 using the emulator PIN on stdin. Accept the test file in the emulator and send it back or send a note containing zesttest. With --cancel-check, cancel the first return offer on Android and retry it on the same connection.

### crates/zest-discovery

- Cargo.toml and src/lib.rs add interface and WinRT dependencies and export the Windows controller.
- src/direct_win.rs starts and stops the publisher, generates credentials and formats the ZD3 invitation.
- src/netif.rs ranks local interfaces and matching subnets. src/mdns.rs ranks peer addresses and isolates the new service type. src/scanner.rs received formatting only.

### apps/zest-gui

- src/screen.rs integrates hosting, QR refresh, status and transfer rates with the existing egui and SQLite workflow. src/screen/speed.rs holds publisher and polling state.

### apps/zest-android

- AndroidManifest.xml declares permissions and version 0.5.0. build-apk.ps1 builds and packages the shared library.
- Under src/org/zestdeck/app, Nearby.java owns the JNI event pump, descriptor handoff and pending downloads. MainActivity.java handles power locks, consent, discovery, QR and transfer status. DirectLink.java manages the group owner, network request and release. ScanActivity.java validates ZD3 and ZD2. LocalDropServer.java prioritizes local IPv4 addresses.

## Verification

Each phase ran cargo check and cargo test with --workspace --locked --offline. Phases 1 and 2 each passed 40 tests. Phase 3 passed 42. One ignored benchmark was then run separately in release mode. Tests cover header serialization, wrong authenticated hash, modified ciphertext, packed entries, out-of-order writes, interrupted range restoration, changed content, filename collisions, invalid PIN, both pairing modes, both directions, decline, withdrawal, cancellation and same-session retries.

The earlier v2 release benchmark transferred 128 MiB of random data in each direction on Windows loopback. PIN runs measured 314.38 and 351.09 MB/s. QR-token runs measured 485.33 and 653.05 MB/s. These single runs time transfer from approval through receipt and exclude pairing and subsequent test comparison. They measure local engine throughput with OS caching. Differences between runs do not establish a pairing-method advantage.

On the API 35 x86-64 emulator, an ADB-forwarded Windows Rust test peer sent a 16,777,231-byte fixture, and Android returned the matching file through a MediaStore URI. The returned bytes matched. Android kept both same-name downloads, confirmed by identical SHA-256 values. A note also passed in the earlier JNI smoke test. Power logs showed CPU lock acquisition and release. Denying Nearby devices returned to LAN pairing. The emulator test used a Rust peer instead of the Windows GUI.

For subsequent physical tests and updated builds see [the Android phone results](DIRECT-DEVICE-TEST.md). At the time of the original emulator tests no physical phone was connected. ARM64 runtime, optical QR scanning, actual P2P host association, Windows driver compatibility and 100–180+ MB/s over physical Wi-Fi are unverified. For that check use a large incompressible file in both directions, repeat three times, compare file hashes and record the median MB/s together with negotiated rates. 100 and 180 MB/s require at least 800 and 1440 Mb/s of payload capacity before wireless overhead.
