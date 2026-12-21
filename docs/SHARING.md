# Pairing and throughput

Open the new build on both devices on the same trusted Wi-Fi or hotspot. Keep the apps in the foreground. Each connection supports batches in either direction, one at a time.

* Android can scan a Windows or Android QR with the ZestDeck scanner. The image picker can also read a saved QR while the invitation is valid. Windows only displays the QR.
* On either platform, select the device displaying the code and enter all four digits, including any leading zero. This is the main PC-to-PC flow. Code discovery requires local multicast DNS. QR carries the IPv4 endpoint directly.
* Confirm the request on the device showing the invitation. Check each batch before accepting. Disconnect to change partners. If the network changes, refresh the code. Guest isolation or firewalls can block local connections.

## Current Direct v2 builds

Read the [v2 test report and build guide](V2-UPGRADE.md) for encrypted pairing, Direct hosting, resume and the one-or-six stream scheduler. The rest of this page records experiments on earlier builds. Their numbers and protocol descriptions are historical.

## Adaptive parallel transfers (Android 0.3 and matching Windows preview)

With matching updated apps, Cancel transfer stops a pending or active batch and leaves the devices paired. Disconnect ends the session. Older peers require disconnecting to stop a transfer. Files already saved remain on disk. The current unverified file is discarded on transfer failure. Live speed and the final batch average use decimal MB/s of original file data. The average includes verification and receipt time on the sender. For short transfers the interface omits the speed.

The earlier zest-transfer batch engine ran one connection per file. The current paired engine can split one large file across three TCP connections. A fresh ticket negotiates them after approval. A single control connection handles requests and receipts. Older paired builds and connections without all three lanes fall back to the original stream. Batches remain sequential so Android can read each shared URI once.

- Below 4 MiB the engine uses the control stream.
- From 4 MiB up to 64 MiB it stripes 512 KiB blocks across lanes when available.
- From 64 MiB it times 8 MiB on one stream and 8 MiB on three. The receiver selects the faster path for the rest. Both timed portions are actual file content. A single BLAKE3 digest spans all portions.
- Each lane stops trying LZ4 when it saves less than about 10%. Fixed-size buffers bound memory. Original byte counts drive progress.

### Development measurements

Windows Rust worker with the Android API 35 emulator. Each row is a single verified round trip using random bytes. Rates use the external worker timer from the payload request or approval to the final receipt or saved event. File sizes in the large runs were 96 MiB plus 89 bytes.

| Test path | To Android (MB/s) | To Windows (MB/s) |
|---|---:|---:|
| 96 MiB, ADB forward, old Windows worker with current Android, single stream | 82.11 | 74.35 |
| 96 MiB, ADB forward, adaptive | 100.06 | 67.56 |
| 32 MiB, ADB forward, three lanes during development | 65.15 | 87.15 |
| 32 MiB, emulator virtual network, three lanes during development | 4.24 | 3.59 |

These samples show mixed results. There is no universal speedup. Windows loopback for 128 MiB ranged from 777.77 to 946.05 MB/s before and 682.91 to 911.93 MB/s with adaptive mode. Different runs can vary with OS caching and CPU scheduling. The phone was disconnected. No physical Wi-Fi rate was measured.

The Android × control was exercised in both directions with a 96 MiB fixture. Both partial destinations were checked. The current Rust regression test cancels pending and active transfers from both sides and verifies new transfers in both directions without pairing again.

## Earlier 0.2 baseline

### Performance goal

Target 60–110 MB/s (480–880 Mb/s) on capable local links. A literal 60–110 Mb/s equals 7.5–13.75 MB/s. Rates here use decimal units. The Windows Wi-Fi connection observed during development negotiated 114.5 Mb/s on 2.4 GHz, at most 14.31 MB/s before overhead. For high throughput test a fast 5 or 6 GHz network with a wired PC if possible. Measure both directions with a large file. Storage speed, signal and congestion can all affect results.

The Rust engine keeps a TCP session open after pairing. For large files a bounded pipeline reuses buffers and overlaps reads with hashing and writes. BLAKE3 verification and receiver receipts are enabled. Android streams selected content through a private worker pipe. The speed display estimates active streaming time. Tests below timed transfers externally and checked the returned content.

| Windows Rust worker and Android API 35 emulator, 32 MiB | To Android | To Windows |
|---|---:|---:|
| ADB port forward, before pipelining | 55.92 MB/s | 63.79 MB/s |
| ADB port forward, pipelined | 72.94 MB/s (583.6 Mb/s) | 72.01 MB/s (576.0 Mb/s) |
| Emulator virtual network, QR image | 5.58 MB/s (44.6 Mb/s) | 3.58 MB/s (28.6 Mb/s) |

These are individual development runs with different network paths. The bridge is a test fixture only. The PIN test supplied the bridge address directly, bypassing multicast discovery. No physical phone, optical QR scan, second PC or Wi-Fi throughput was verified in this run. The virtual network test does not isolate the impact of pipelining. Both pairing methods use the same file protocol.

Run `cargo test -p zest-direct --release --test pairing rate -- --ignored --nocapture` for the 128 MiB desktop loopback test. Four verified runs after the change ranged from 730.91 to 930.30 MB/s. This measures the local engine with OS caching.

See [Microsoft network performance tuning](https://learn.microsoft.com/windows-server/networking/technologies/network-subsystem/net-sub-performance-tuning-nics) and [Android emulator network addressing](https://developer.android.com/studio/run/emulator-networking-address).

## Historical notes for the retired interface

# From choosing a connection to choosing a recipient

## Reference and scope

Zapya's published [mobile flow](https://blog.izapya.com/2021/05/28/how-to-share-files-on-zapya/) makes a group recognizable by its avatar or QR. Its [PC workflow](https://blog.izapya.com/2022/11/20/the-fastest-and-easiest-ways-to-transfer-files-to-your-pc/) supports selecting and dragging files. See the [artifact study](ZAPYA-STUDY.md) for evidence and limits. The design uses those interaction patterns with original ZestDeck artwork. It assumes an existing shared network. No automatic hotspot creation, Bluetooth discovery or compatibility with other vendors' transfer protocols is implied.

Reviewed the Windows egui and Android activity home screens, incoming prompts, selection, status, history, settings, guest links and failure recovery. Compared the prior GUI and activity in source with actual Windows renders and the connected phone. This was an engineering review. It did not include a moderated usability study or full screen-reader testing.

## Decisions

| Priority | Area | Previous experience | Change and rationale |
| --- | --- | --- | --- |
| High | Both home screens | Users had to decide between sending, receiving, enabling uploads and connecting. | Open the app to receive. Choose a file and a named device to send. Both entry orders work. |
| High | Android sharing | The system share sheet led to a network hosting prompt. | It stages files locally. Tapping one recipient expresses who should get them. |
| High | Windows inbox | A nearby phone could see the PC while uploads returned 403. | Both clients advertise the Rust receiver and ask per batch. The old fixed-port upload switch is gone from this GUI. |
| High | Transfer feedback | Connection, approval and completion were easy to confuse. | Show waiting, byte progress, measured speed and final status. Keep the selection available after a failed send when no new files have been chosen. |
| Medium | Discovery | Fixed radar positions obscured the next action and crowded devices. | A scrolling list shows device type and name. An empty list explains Wi-Fi and hotspot setup. Android resolves one service at a time and discards stale callbacks. |
| Medium | Guest access | QR, links and technical controls competed with the primary action. | Share by link contains browser access, QR and the explicit stop action. Links are optional and private to the holder only while kept secret. |
| Medium | Visual hierarchy | The old receive controls occupied top-level navigation. | The folder illustration and orange picker anchor both screens. The phone uses large touch targets and the desktop preserves drag-and-drop. Text accompanies status color. |

## Timing on the phone hotspot

Measured the Windows and ARM64 Android Rust workers across the actual hotspot. Each cell is the median of three runs. The timer starts at authorization and ends after the receiver reports saved files and the sender gets its receipt. The Windows driver includes local control-pipe overhead. USB ran the test controller. Payloads crossed the hotspot. Discovery, picker, application rendering, Android content providers and user decision time are outside these measurements.

| Payload and direction | Earlier worker | Batch receipts | Observed change |
| --- | ---: | ---: | ---: |
| 64 × 8 KiB, Windows to Android | 1,406 ms | 262 ms | 5.37× as fast |
| 64 × 8 KiB, Android to Windows | 1,537 ms | 439 ms | 3.50× as fast |
| 32 MiB, Windows to Android | 4.86 MB/s | 5.77 MB/s | +19% |
| 32 MiB, Android to Windows | 2.19 MB/s | 3.21 MB/s | +47% |

Raw times in milliseconds, in run order

| Direction and workload | Before | After |
| --- | --- | --- |
| Windows to Android, batch | 1153, 1406, 2640 | 262, 203, 325 |
| Android to Windows, batch | 1537, 2203, 1491 | 853, 291, 439 |
| Windows to Android, large | 8721, 6091, 6910 | 5818, 6092, 5121 |
| Android to Windows, large | 17285, 12911, 15311 | 13111, 7726, 10441 |

The earlier worker waited for a receipt after every file. Compatible peers now send one final receipt and still hash each file. Mixed versions retain per-file receipts. Both reuse bounded buffers in the new path. One-file transfers have no receipt-count advantage. Wireless conditions varied considerably and three runs cannot isolate the cause of the large-file changes. No Zapya or AirDrop throughput was measured.

## Verification and remaining gaps

- Windows to phone passed with a 16 MiB generated file, visible progress, SHA-256 equality and Android media indexing. A smaller file also made a full round trip via the Android share sheet. The Windows test build drove its own acceptance widget for a single expected fixture. The distributed build requires human approval.
- A separate inbound test executable timed out under its Windows Firewall rule. The installed app path worked with the original firewall unchanged. A declined offer restored the phone's selection.
- The Windows guest page opened in Android's embedded browser. The download preserved a same-name original. The phone's link served the file to Windows and accepted a return upload from the Windows application test. Stopping sharing closed the link. Compared hashes on generated files. QR rendering was inspected. Physical camera scanning was not tested.
- Desktop app consent was exercised separately on loopback. Browser interoperability also covers 4 MiB transfers, duplicate names and interrupted writes. Android light and dark modes were checked on the physical phone.
- Preview verdict — suitable for trusted-network trials. Test two independent PCs, two phones, gesture and screen-reader navigation, background behavior, disk exhaustion and unreliable networks before broader release. Encryption and peer authentication remain open work.
