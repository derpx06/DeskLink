# DeskLink for Windows

A native window (C#, WinUI 3, in `DeskLink/`) on the engine the Linux app runs too (`../engine`, Rust, built as `desklink_engine.dll`).
How they talk: [`docs/ENGINE-API.md`](../docs/ENGINE-API.md). Windows 10 (version 1809) or newer, x64 and ARM64.

## Building

Needs Rust 1.85 or newer, the .NET 10 SDK, Python, Inno Setup 7, Microsoft's C++ build tools and GStreamer's MSVC packages (runtime and
development). [`.github/workflows/windows.yml`](../.github/workflows/windows.yml) installs all of it and is the exact recipe.

```powershell
cargo build --release --locked --manifest-path engine/Cargo.toml
windows/package.ps1 -Engine engine/target/release -GStreamer C:\gstreamer -Arch x64
```

That makes `windows/out/DeskLink-setup-x64.exe`: it installs for one person, without an administrator.

| Here | What it is |
|---|---|
| `DeskLink/Engine` | The six C functions, and the state they say |
| `DeskLink/Model` | The shapes of what the engine says |
| `DeskLink/Shell` | The windows, the tray icon, notifications, dialogs |
| `DeskLink/Pages`, `DeskLink/Views` | The pages and what they are made of |
| `DeskLink/Theme` | Colours, type, the backdrop |
| `DeskLink.iss`, `package.ps1`, `gstreamer.py` | The installer and what goes into it |

What only Windows needs of the engine (Glide's hooks, the clipboard, sound, screens, the firewall) is in `../engine/src/os/windows`.

## Not there yet

Using a phone or tablet as a second screen (Extend), unlocking Windows with the phone, and phone calls over Bluetooth. The app says so where
they would be.
