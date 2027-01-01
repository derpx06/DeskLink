# Contributing

Thank you for looking. DeskLink is made by a few people, so every bit helps.

## Ways to help

- **Star the repository.** It helps others find DeskLink.
- **Try it and report what breaks.** Your phone and your desktop are probably a
  pair nobody has tested. [Open an issue](https://github.com/derpx06/DeskLink/issues/new/choose)
  with the details from About in the app: they hold nothing personal.
- **Suggest something.** Say what you were trying to do.
- **Translate the Android app.** The words are in
  `android/src/main/res/values/`, and each language has its own
  `values-<language>/` folder beside it.
- **Write code.** Issues marked
  [good first issue](https://github.com/derpx06/DeskLink/labels/good%20first%20issue)
  are a fair start. For anything large, open an issue first so we can agree on
  the approach.

Found a security problem? Please follow [`SECURITY.md`](SECURITY.md) and do not
open a public issue.

## Where things are

| Folder | What it is |
|---|---|
| `src/`, `core/` | The Linux app (Rust, GTK 4) and the logic every computer shares |
| `android/` | The Android app (Kotlin) |
| `windows/`, `control/` | The Windows app (C#, WinUI 3) and its helper for full control |
| `macos/` | The Mac app (Swift) |
| `engine/` | The Rust engine the Windows and Mac apps run on |
| `relay/` | The relay server, switched off for now |
| `website/` | The website |

[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) says how the computer side fits
together and how to add a feature;
[`android/docs/ARCHITECTURE.md`](android/docs/ARCHITECTURE.md) does it for the
phone. What to install first is under "Build from source" in the
[README](README.md#build-from-source). The Windows app has its own
[notes](windows/README.md), and the Mac app has [its own](docs/MACOS.md).

## Sending a change

1. Fork the repository and make a branch from `master`.
2. Make the change, with a test when it changes how something behaves.
3. Run the checks below for the part you changed.
4. Open a pull request. Say what it does, and add a picture if it changes how
   something looks. The same checks run on it by themselves.

## The checks

Linux app:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Core crate (`core/`, standalone like the relay):

```sh
cargo fmt --check --manifest-path core/Cargo.toml
cargo clippy --all-targets --manifest-path core/Cargo.toml -- -D warnings
cargo test --manifest-path core/Cargo.toml
```

Relay (in `relay/`):

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Android app (in `android/`, with JDK 17):

```sh
./gradlew testDebugUnitTest lintDebug
```

Windows and Mac: the engine is tested with
`cargo test --manifest-path engine/Cargo.toml`, the Mac app with
`swift test --package-path macos`.

Packaging metadata:

```sh
meson setup build && meson test -C build
```

Unit tests are inline `#[cfg(test)]` modules. Changes to pairing, handover,
reconnection or the UI also need a run on a real phone with the DeskLink
Android app; `cargo test` does not cover the two-device paths.

## Things that must not change

- The identifiers `derx06.desklink.com`, the `desklink` executable and the
  `~/.config/desklink/` directory. They are installed and persisted.
- The wire contract with the Android app. A change to packet types, envelopes,
  channels, the handshake or the enabled feature profile needs the matching
  change in the Android app. The WebRTC feature profile in
  `src/device_links/features/registry.rs` must equal Android's
  `WebRtcFeatureProfile` exactly.

## License

Contributions are accepted under GPL-3.0-or-later.
