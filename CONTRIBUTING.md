# Contributing to ZestDeck

Start with the [build instructions](README.md#build). Use stable Rust and commit Cargo.lock with dependency changes. The current apps are the Windows GUI in apps/zest-gui and the Android activity in apps/zest-android. Both use crates/zest-direct. The web, CLI and alternative desktop experiments have separate protocols.

## Local checks

```sh
cargo check --workspace --locked
cargo test --workspace --locked
cargo fmt -p zest-direct -p zest-gui -- --check
```

On Windows, test folder preparation with `cargo test -p zest-gui folder_roundtrip --locked`. Run the optional project_transfer test only in a clean checkout. It copies the checkout through a local loopback connection. Use synthetic files for device tests.

## Pull requests

- State the problem, describe the change and include a regression test. List platforms tested and any checks skipped.
- For protocol changes, update [the direct protocol notes](docs/V2-UPGRADE.md). Check old peers, cancellation, interrupted ranges, invalid lengths and authentication failures.
- For performance changes, record file sizes, direction, route, build type, MB/s over several runs and how you verified the received bytes. Separate loopback and device measurements.
- Keep personal paths, pairing images, credentials, user files and local signing material out of issues and commits. Follow the [security policy](SECURITY.md) for private reports.
- Keep feedback respectful and focused on the work. Document the origin and license of added assets or dependencies.

Contributions are accepted under MIT OR Apache-2.0. Retain third-party notices.
