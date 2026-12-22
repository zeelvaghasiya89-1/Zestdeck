<p align="center">
  <img src="artwork/app.png" alt="" width="88" height="88">
</p>

<h1 align="center">ZestDeck</h1>

<p align="center"><strong>Share files between nearby Windows PCs and Android phones over local Wi-Fi.</strong><br>
Pair once, then send in either direction. No account, subscription, or cloud relay required.</p>

<p align="center">
  <a href="https://github.com/zeelvaghasiya89-1/Zestdeck/actions/workflows/ci.yml"><img alt="Build and test status" src="https://github.com/zeelvaghasiya89-1/Zestdeck/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="CHANGELOG.md"><img alt="Version 0.5.0 beta" src="https://img.shields.io/badge/v0.5.0-beta-65EBCE?labelColor=12243E"></a>
  <a href="#license"><img alt="MIT or Apache 2.0" src="https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-65EBCE?labelColor=12243E"></a>
</p>

<p align="center">
  <a href="https://zestdeck.tech">Website</a> ·
  <a href="#build">Build from source</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="ROADMAP.md">Roadmap</a> ·
  <a href="CONTRIBUTING.md">Contribute</a>
</p>

<p align="center">
  <a href="https://apps.microsoft.com/detail/9N83KGPXH4S2"><img src="artwork/microsoft-store.svg" width="161" height="44" alt="Get ZestDeck from the Microsoft Store"></a>
</p>

<p align="center">
  <a href="https://github.com/zeelvaghasiya89-1/Zestdeck/releases/download/v0.5.0-beta.2/ZestDeck-0.5.0-beta.2-Android-arm64.apk">Android ARM64 APK</a> ·
  <a href="https://github.com/zeelvaghasiya89-1/Zestdeck/releases/download/v0.5.0-beta.2/ZestDeck-0.5.0-beta.2-Windows-x64-unsigned.exe">Portable Windows x64 EXE (unsigned)</a> ·
  <a href="https://github.com/zeelvaghasiya89-1/Zestdeck/releases/tag/v0.5.0-beta.2">Release notes and checksums</a>
</p>

![ZestDeck on Windows showing the drop area, QR pairing and four-digit code](artwork/windows-share.png)

> [!IMPORTANT]
> **Beta preview** — Use matching builds on both devices. For now, share only non-sensitive files on networks you trust. The QR code above is a sample. See [security](SECURITY.md) and [privacy](PRIVACY.md).

## Your first transfer

1. **Connect** both devices to the same Wi-Fi network or phone hotspot. Open ZestDeck on each device and keep both apps in the foreground.
2. **Pair** using one of the methods below. Confirm the request on the device displaying the code.
3. **Send** files, text, or a link from either device. Review the incoming batch and choose **Accept** on the other device.

| Devices | How to pair |
| --- | --- |
| Windows ↔ Android | Scan the PC’s QR code in the Android app, or enter four digits on either device. |
| Windows ↔ Windows | Select the other PC and enter its four-digit code, including any leading zero. |
| Android ↔ Android | Show a QR code on one phone and scan it on the other, or use four digits. |

Find received files in `Downloads/ZestDeck`. Android 8 and 9 use app-specific storage. **Cancel transfer** stops a batch and keeps matching devices paired. **Disconnect** ends the session.

## What you can do

- **Move a folder.** Drop it into the Windows app. ZestDeck prepares a ZIP that preserves the folder structure. For Rust projects, **Source only** skips build output and common local data. Review the archive before sharing it.
- **Work offline.** Once installed, the apps can exchange files on a local network without internet access. Direct v2 uses SPAKE2 for pairing and AES-128-GCM for encrypted transfers.
- **Track real throughput.** Transfers show measured MB/s. Larger batches can use up to eight parallel streams. ZestDeck learns which settings work well for each device pair. The Speed screen shows estimated network limits before overhead.

See the [usage guide](docs/USAGE.md) for Wi-Fi Direct, permissions, folder limits, and troubleshooting. Read the [device tests](docs/DIRECT-DEVICE-TEST.md) and [adaptive transfer design](docs/V2-UPGRADE.md#adaptive-transfers) for performance details.

## Build

Clone the repository and run the commands below from its root. Use stable Rust and PowerShell 7 on Windows.

```powershell
git clone https://github.com/zeelvaghasiya89-1/Zestdeck.git
cd Zestdeck
cargo test --workspace --locked
```

### Windows

Install your Rust toolchain’s native build tools, including the Windows SDK resource compiler for MSVC or `windres` for MinGW.

```powershell
cargo build --release --locked -p zest-gui
./target/release/ZestDeck.exe
```

For a per-user installation, run `./Package-Windows.ps1` followed by `./Install-ZestDeck.ps1`. The installer checks the executable against its packaged checksum.

### Android

Use an ARM64 Android device, a JDK with Java 11 support, and the [SDK and NDK versions used by CI](apps/zest-android/sdk-packages.txt). Set `ANDROID_HOME`, `ANDROID_NDK_HOME`, and `JAVA_HOME` to your local installations.

```powershell
rustup target add aarch64-linux-android
./apps/zest-android/build-apk.ps1
```

The debug APK is written to `dist/v2/ZestDeck.apk`. Keep signing keys private. See [signing and publishing](docs/SIGNING_AND_PUBLISHING.md) for release builds.

## Inside the project

| Component | Responsibility |
| --- | --- |
| [Shared engine](crates/zest-direct) | Rust pairing, sessions, encryption, and transfer tuning |
| [Windows app](apps/zest-gui) | Rust and egui desktop interface, file selection, and folder packaging |
| [Android app](apps/zest-android) | Java interface, file picker, camera, and network discovery backed by Rust |

The experimental CLI and older web tools use separate protocols. For compatibility details, see the [platform matrix](docs/PLATFORM.md).

## Team

- [@zeelvaghasiya89-1](https://github.com/zeelvaghasiya89-1) · Repository owner
- [@tejassheliya7-beep](https://github.com/tejassheliya7-beep) · Collaborator

## Contributing

[Report a bug](https://github.com/zeelvaghasiya89-1/Zestdeck/issues/new/choose) or read the [contribution guide](CONTRIBUTING.md) before opening a pull request. Include both devices, their app versions, and the network type when reporting a transfer issue. Keep pairing codes and personal files out of reports.

For vulnerabilities, follow the [security reporting instructions](SECURITY.md).

## License

Choose either the [MIT License](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE). See [third-party notices](NOTICE.md) for Poppins, ZXing, and other dependencies.
