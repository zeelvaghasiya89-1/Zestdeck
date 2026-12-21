# Nearby sharing | Reference study and device results

## What Zapya does

| Pair | Evidence and limits | ZestDeck implementation |
| --- | --- | --- |
| Phone to phone | Zapya documents a group creator, join by avatar or QR, and file QR sharing [1]. | Both Android apps advertise while open. Select files, tap a name, accept on the other phone. Requires a common LAN. Not tested with two phones. |
| Phone to PC | The PC can host a hotspot group, with Android joining via discovery or QR [2]. The installed Android resources describe same Wi-Fi and a PC wireless adapter for hotspot mode. | Phone picker streams selected content through the native worker. Windows asks for approval and records verified results. |
| PC to phone | Zapya documents joining the phone group [3] and selecting or dropping files after connecting [4]. | Desktop discovers Android over mDNS, sends a batch offer and waits for an explicit answer from the phone. No manual link or separate Receive switch for Nearby. |
| PC to PC | Shared-network and group workflows are documented generally [5]. I did not verify a Zapya PC-to-PC session or find an authoritative specific walkthrough. | Same Rust protocol on both endpoints. Loopback tests passed. No two-machine test. |

1. [Zapya group and QR flow](https://blog.izapya.com/2021/05/28/how-to-share-files-on-zapya/)
2. [Android and PC group](https://blog.izapya.com/2021/12/15/how-to-share-files-to-other-platforms/)
3. [PC joining an Android group](https://blog.izapya.com/2022/05/20/zapya-control-pc/)
4. [Connected PC and browser options](https://blog.izapya.com/2022/11/20/the-fastest-and-easiest-ways-to-transfer-files-to-your-pc/)
5. [Sending and receiving on shared Wi-Fi](https://blog.izapya.com/2023/02/26/best-practices-zapya-transfer/)

## REA evidence

- Android 7.1.1 (7110), com.dewmobile.kuaiya.play, REA ADB ev_ca8c8d56613a54adf6da7acbb48b9879296c8f5dc0ef74f3dea79ac0718f65e7. APK SHA-256 e8a716d4e48eeb19139de5c263a914299315ca7c41d8af19fbd29d1ea0ff5d40. Archive inventory ev_982a7275b6d40b278784412e235626b76275027287cb764c141b07860db8b68e. Android SDK resource dump corroborated the UI vocabulary. REA's JADX provider was unavailable.
- Windows installer linked from izapya.com, Zapya 2.8.0.3, x86 PE, Authenticode verified for Dewmobile USA, Inc. SHA-256 16eb79f81833779b61d92e731ea32a37a57c17f6306c2758f6fc826155107ecf. REA resource evidence ev_fe07db3c0ffb9ab657e9fee5164e01f23dc1c58989df0b28d6c63383ee94377c. Static installer evidence only. No Zapya installation, execution, protocol capture or speed comparison. No vendor code or assets in the build.

## Verification and costs

The Android phone and Windows PC shared the phone hotspot. Native worker tests transferred a 16 MiB file and an empty file in both directions. SHA-256 af16dcb320aff894524e244924bdcfbff637be8dda1be59e130606fd1e943d49 matched in both directions. Decline produced no payload. Times including USB test harness overhead were 3.127 s to the phone and 4.502 s to the PC. These are not throughput limits.


Google's [migration workflow](https://github.com/google/skills/tree/main/skills/developers/migrate-to-rust) was applied to the streaming path. Twelve Java/Rust byte fixtures matched. Five local 16 MiB write runs had medians of 8.81 ms for Java and 10.41 ms for Rust. Only the Rust loop computed a digest. Peak process working sets were about 66.9 and 37.9 MiB respectively, including runtime overhead. This does not establish a language or network speed advantage. The app UI, Android content provider bridge and Web Drop remain platform-specific. Branch coverage, custom SIMD, PGO and maximum throughput were not established.

