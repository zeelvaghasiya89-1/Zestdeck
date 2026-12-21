# Windows and Android phone Wi-Fi Direct test

Both runs used the same 201,326,592-byte random fixture, a single encrypted session, six TCP data connections plus control, and SHA-256 verification after each transfer. USB ADB controlled Android and read the test checksums. File payloads used the Wi-Fi Direct subnet. Rates are decimal MB/s measured from the start of streaming through completion, excluding approval and setup.

| Group owner | Network | PC to Android phone | Android phone to PC |
| --- | --- | --- | --- |
| Windows, phone hotspot also active | Channel 1, 2.4 GHz, [local IP] ↔ [local IP] | 32.900 s, 6.12 MB/s | 40.170 s, 5.01 MB/s |
| Android phone, hotspot off | Channel 149, 5 GHz, [local IP] ↔ [local IP] | 5.172 s, 38.93 MB/s | 5.593 s, 36.00 MB/s |

Fixture SHA-256 was 83b366bf0ec21033538f6741b5be982767b8b32c3ff95085a8fa34265ed393e6. A separate 5 GHz send on channel 36 measured 34.50 MB/s. One attempt on channel 161 lost the connection before the pairing prompt. A later run waited for the route to settle before connecting. The cause of the earlier failure is unconfirmed. No sustained minimum speed is established. The 480 Mbps Direct negotiation limits raw capacity to 60 MB/s before overhead. The restored hotspot's 866.7 Mbps reading is a separate network.

The installed Android app ran against a temporary Windows release test peer using ZestDeck's production Rust Session and DirectHost. Windows GUI automation was unavailable. The Windows GUI was installed and launched. Its complete button flow was not exercised. The 5 GHz run used temporary network credentials supplied by the Android app's QR and the Windows test peer consumed its endpoint and token. The manual Connect a PC instructions were added after the runs. They were compiled and installed but were not separately exercised.

## Repeat the faster setup

1. Turn off Personal hotspot on the phone and enable Wi-Fi. Devices using the hotspot will temporarily lose internet.
2. Open ZestDeck on the phone and select Speed → Host 5 GHz Wi-Fi Direct. Approve Nearby devices if prompted.
3. Tap Connect a PC. Join that temporary network from Windows Wi-Fi settings. Stay connected if Windows reports no internet.
4. Once connected, open ZestDeck on Windows or refresh its QR. Use the phone's Scan QR code button and approve pairing on Windows.
5. Send in either direction. Disconnect when done, then restore the hotspot if needed.

Changes after the first test include TCP keepalive for abandoned connections, filtering link-local Direct addresses, Android connection-loss handling, hotspot conflict guidance, group frequency reporting and the PC connection instructions. Workspace checks passed with 42 tests passed and one opt-in benchmark ignored. No Windows adapter preference was changed. Temporary network profiles were removed.

## Hotspot and automatic path selection

The Android phone hosted a 5 GHz hotspot on channel 149. The Windows Realtek 8852BE connected at [local IP] and Android listened at [local IP]. Windows reported 480 Mbps in each direction during testing. An earlier 866.7 Mbps reconnect reading was transient. These runs do not establish the exact modulation, channel width or stream count at the instant of that reading.

| Build | PC to phone | Phone to PC |
| --- | ---: | ---: |
| Before selection | 33.22 MB/s | 37.06 MB/s |
| Automatic selection | 37.97 MB/s | 39.73 MB/s |

Each round trip used a fresh 192 MiB random file. Source, downloaded copy and returned copy matched by SHA-256. The final fixture SHA-256 was 35d8a6524eed38271285de843f537cedee73764f424d7a97e6bb24a4ac1ed9f0. An additional send measured 36.25 MB/s. These are single observations on a variable radio link. They do not prove a speedup caused by selection. The test used the installed Android app and a Windows release peer running the same Rust session code as the GUI. Both installed binaries matched the build hashes.

For batches of at least 4 MiB, updated peers exchange local interface candidates inside the encrypted control session after approval. The original connection stays open. If multiple shared private IPv4 paths are available, the engine measures a 1 MiB sample per candidate in the transfer direction using a separate authenticated socket. It considers up to four paths, keeps the current path for close results and retries the original route if alternate lane setup fails. Only new batches select a path. Small batches and single-route transfers skip sampling. The selector does not start, stop or reconfigure radio networks, move a live transfer or recover a lost control connection. It cannot compare mutually exclusive hotspot and Direct setups while one is offline.

The phone and PC shared only the hotspot during the final test. Local tests exercised path ranking, fallback and authenticated probes in both directions. Simultaneous multi-interface switching on this hardware remains unverified.
