# ZestDeck 0.5.0 beta candidate

[Getting started](START-HERE.txt) · [Release notes](CHANGELOG.md) · [Privacy](PRIVACY.md) · [Beta checklist](docs/BETA.md) · [Roadmap](ROADMAP.md)

Free, open-source local file sharing for Windows and Android. No account, subscription or cloud relay. This preview is for non-sensitive files on trusted Wi-Fi. Direct v2 uses SPAKE2 and AES-128-GCM. Install matching versions on both devices. See the [upgrade and test report](docs/V2-UPGRADE.md). See [security](SECURITY.md).

[Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Third-party notices](NOTICE.md)

## Dashboard

Both apps use **Share**, **Transfers** and **Speed**. On Windows, use the sidebar. On Android, use the bottom navigation.

On Android, tap **Choose files** to prepare a selection. Use **Scan QR** to read another screen or **Show my QR** to let another phone pair. To enter a four-digit code, select the other device from the list. After approval either device can send. Find received files with the folder icon. The menu also lets you share a file through another app.

On Windows, drop files and folders on Share, use Ctrl+O, or add a text note. The QR code and your four-digit code are shown alongside your selection. Click the QR to enlarge it or select Enter a code to pair with another computer. Escape returns to Share before pairing. Once paired, review the selection and click Send. Transfers shows history and Speed opens the connection settings.

### Sending folders from Windows

Choose **Add folder** or drop a directory. Windows prepares a temporary ZIP in the background. Extract the received ZIP to restore subfolders and empty directories. Allow enough temporary disk space for the full folder. Links and junctions are rejected. You can send up to 512 individual items per batch, with each ZIP counting as one.

For Rust projects, **Source only** excludes build directories and common local data. Review the archive before sharing publicly. **Entire folder** may include private files and keys.

On Windows, **Cloud folder** copies a file to a synced folder you choose. Your chosen provider handles any remote sync. ZestDeck does not have a cloud backend.

The interface uses [Poppins](docs/Poppins-OFL.txt) under the SIL Open Font License.

## Speed settings

Open **Speed** to check the current Wi-Fi link and choose whether to keep the device awake while files move. The link figures in MB/s are theoretical limits before overhead. Actual transfer speed appears during sharing. Android reports its connection as a Wi-Fi client. For a phone hotspot, check the connected PC. Windows reads English netsh interface labels and falls back to Settings when details are unavailable.

Keep-awake is off by default and resets on app restart. Windows blocks idle sleep during transfers while allowing the display to switch off. Android keeps the screen on while the app is visible during transfers. Both can increase battery use. Android also requests temporary Wi-Fi and CPU locks while transferring. Optional Wi-Fi Direct hosting and joining request Nearby devices permission on Android 13+ or location permission on older supported releases.

## Connect and share

Open the new build on both devices on the same trusted Wi-Fi or hotspot. Keep the apps in the foreground. Each connection supports batches in either direction, one at a time.

* Android can scan a Windows or Android QR with the ZestDeck scanner. The image picker can also read a saved QR while the invitation is valid. Windows only displays the QR.
* On either platform, select the device displaying the code and enter all four digits, including any leading zero. This is the main PC-to-PC flow. Code discovery requires local multicast DNS. QR carries the IPv4 endpoint directly.
* Confirm the request on the device showing the invitation. Check each batch before accepting. Disconnect to change partners. If the network changes, refresh the code. Guest isolation or firewalls can block local connections.

Batches below 4 MiB use one TCP connection. Matching builds adapt larger transfers across 1, 2, 3, 4, 6 or 8 streams. See [how tuning works](docs/V2-UPGRADE.md#adaptive-transfers). Updated peers automatically compare available shared network paths when there is more than one. See [physical device results and limits](docs/DIRECT-DEVICE-TEST.md). Choose **Cancel transfer** to withdraw a pending request or stop the current batch. Both updated apps stay paired and the sender can retry. **Disconnect** ends the session. With an older peer, the app labels the action **Stop and disconnect**.

After pairing, choose files or send text as a note. Received files go to Downloads/ZestDeck (app-specific storage on Android 8–9). Check [benchmarks and limits](docs/SHARING.md).

## Build

Use stable Rust with Cargo. From the project root on Windows, run

```powershell
cargo test --workspace --locked
cargo build --release --locked -p zest-gui -p zest-cli
./target/release/ZestDeck.exe
```

For a per-user GUI installation, run ./Package-Windows.ps1 in PowerShell 7, then ./Install-ZestDeck.ps1. Only dist/v2/ZestDeck.exe with its matching checksum will install. The experimental CLI is built separately. The CLI also supports discover, drop and send-link.

Android requires an ARM64 device, the Android SDK with build-tools 36.0.0 and platform android-37.0, an Android NDK and a JDK supporting Java 11. Set ANDROID_HOME, ANDROID_NDK_HOME and JAVA_HOME as needed.

```powershell
rustup target add aarch64-linux-android
./apps/zest-android/build-apk.ps1
```

Find the debug-signed APK in dist/v2. Keep the local signing key private. Production signing is separate.

## Implementation

The Windows UI uses Rust and egui. Android uses Java for the activity, system file picker, network service discovery and camera. Both share the Rust [Nearby engine](crates/zest-direct). The older desktop and web front ends are separate experiments. See the [pairing guide and performance measurements](docs/SHARING.md), [platform matrix](docs/PLATFORM.md) and [reference study](docs/ZAPYA-STUDY.md).

The Android scanner uses [ZXing Core 3.5.3](https://github.com/zxing/zxing/tree/zxing-3.5.3/core), copyright ZXing authors, under [Apache-2.0](LICENSE-APACHE). The build downloads the checksum-verified JAR from Maven Central.

Dual licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
