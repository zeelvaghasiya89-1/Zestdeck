# ZestDeck nearby transfer migration

## 1. Audit
The Google migration scanner measured five Java files with 1,287 code lines, 2.7% comments, maximum nesting 8 and largest file 804 code lines. Its 135 heuristics are not confirmed bugs. MainActivity.populateRadarCards depended on a fixed web port, a separately enabled PC switch and manual links. LocalDropServer.receiveUpload stored bytes without a receipt digest. The previous QR mode remains available.

## 2. Architecture
Move file streaming, framing, duplicate handling, content verification and completion from LocalDropServer and DropDownload into crates/zest-direct. Use safe Rust on both devices. Android keeps NSD, the content picker, consent and lifecycle. Use a packaged native worker with anonymous pipes to handle Android content URIs. Desktop calls the same library directly.

## 3. API
Rather than asking the sender to enter a private URL through openUrl, choose a discovered peer and call zest_direct::send with a bounded file list. The receiver sees the count, filenames and byte total before accepting. Keep manual room links for browsers.

## 4. Verification
Exercise exact byte parity, collision handling, cancellation, invalid names, truncation, zero-length and multiple files. Check the installed mobile worker in both directions and compare hashes. Aim for 95% coverage where measurable.

## 5. Performance
Compare the Java store and Rust copy paths on deterministic local data. Local measurements exclude Wi-Fi and do not predict wireless throughput. Stream bounded chunks without loading entire files. Profile before considering parallel streams. No custom SIMD or PGO claims.

## 6. Rollout
Build both targets, verify the worker first, integrate apps and keep a rollback copy. Use trusted networks only. This transport checks bytes but does not encrypt or authenticate peers. Future work includes authenticated sessions, native iOS and adverse-network tests.

