# ZestDeck Wire Protocol RFC (v1.0)

This document is the single source of truth for the ZestDeck wire protocol, reconciling the A-to-Z Blueprint and the Atomic Implementation Plan.

## 1. Service Identity & Discovery
- **mDNS Service Type:** `_zestdeck._tcp.local.`
- **Default Port:** TCP/UDP `53317`
- **Multicast Compatibility:** `224.0.0.0/24` link-local multicast block for Android Wi-Fi stacks
- **TXT Records:**
  - `id`: Hex-encoded Ed25519 public key (32 bytes = 64 hex chars)
  - `alias`: UTF-8 human-readable device alias (e.g., `Amber-Falcon-Win`)
  - `os`: `windows` | `macos` | `linux` | `android` | `ios` | `web`
  - `proto`: `1`
  - `vis`: `paired` | `everyone`
- **Direct URI Scheme:**
  `zestdeck://direct?ip=<ip>&port=<port>&id=<hex_node_id>`

## 2. Transport & Security
- **Encryption:** TLS 1.3 only (`TLS_AES_256_GCM_SHA384`, `TLS_CHACHA20_POLY1305_SHA256`)
- **Identity:** Persistent Ed25519 keypair wrapped in a self-signed X.509 certificate
- **Authentication:** Trust-On-First-Use (TOFU) with pinned Ed25519 keys stored in SQLite
- **MITM Verification (SAS):** SHA-256 over `sorted(node_id_a, node_id_b) || context_secret` formatted as a 4-word mnemonic and a 6-digit numeric code

## 3. Wire Framing
All messages on a control or data stream are prefixed or framed deterministically:

### 3.1 Control Messages
Length-prefixed UTF-8 JSON: `[len: u32 BE][json_bytes]`
1. `Hello`
2. `PrepareTransfer`
3. `TransferResponse`
4. `CommitRequest`
5. `CommitAck`
6. `Cancel`

### 3.2 Route-Independent Binary Chunk Frame
Fixed **32-byte header** (big-endian), followed by `bao_slice_len` bytes of proof slice and `payload_len` bytes of raw or LZ4-compressed data:

| Offset | Size | Field | Description |
| :--- | :--- | :--- | :--- |
| 0 | 2 | `magic` | `0x5A 0x44` (`"ZD"`) |
| 2 | 1 | `flags` | bit 0 = `COMPRESSED_LZ4`, bit 1 = `LAST_CHUNK` |
| 3 | 1 | `version` | Protocol frame version (`0x01`) |
| 4 | 4 | `file_id` | Compact per-session file identifier |
| 8 | 4 | `block_index` | Zero-based block index |
| 12 | 8 | `offset` | Uncompressed byte offset within the file |
| 20 | 4 | `payload_len` | Wire length of payload bytes (compressed if flag set) |
| 24 | 4 | `bao_slice_len` | Wire length of verification/outboard slice |
| 28 | 4 | `reserved` | Reserved (must be `0`) |

**Integrity & Compression Rule:** BLAKE3 / chunk-group hashes are always computed on the **uncompressed** plaintext bytes. LZ4 compression (`lz4_flex`) is applied per-frame on the wire when beneficial, and automatically bypassed for already-compressed media/archive extensions.

## 4. Adaptive Block Sizing
Block size scales as a power of two between **128 KiB** (`131,072`) and **16 MiB** (`16,777,216`) targeting at most ~2,000 blocks per file.

## 5. Transfer State Machine
```
Idle -> Discovering -> Handshaking -> AwaitingApproval -> Streaming -> Verifying -> Committed
                                                                    \-> Paused -> Streaming
Any non-terminal state -> Failed(TransferError)
```
