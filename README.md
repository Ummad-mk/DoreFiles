<p align="center">
  <img src="assests/doremon-files.png" alt="DoreFiles logo" width="140">
</p>

<h1 align="center">DoreFiles</h1>

<p align="center">
  <b>A blazing-fast Windows file manager in Rust — with a Doraemon-inspired theme, custom icons, and offline mascot.</b><br>
  Tabs, dual panes, archives that open like folders, and instant preview on <kbd>Space</kbd>.
</p>

<p align="center">
  <a href="https://github.com/Ummad-mk/Doremon-Files/releases/tag/v1.0.0"><img alt="Release v1.0.0" src="https://img.shields.io/badge/release-v1.0.0-0074C2?style=for-the-badge"></a>
  <img alt="Platform Windows" src="https://img.shields.io/badge/Windows_11-x64_%7C_ARM64-3DB4FF?style=for-the-badge&logo=windows11&logoColor=white">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-E5A317?style=for-the-badge"></a>
</p>

---

## What's New in v1.1.0

- **DoreFiles Default Theme**: Built-in `DoreFiles` theme (`ThemePref::Doremon`) set as the default out of the box, adapting automatically to Windows Light and Dark mode:
  - **Doraemon Blue** (`#0074C2` light / `#3DB4FF` dark) for active selections, focus rings, and primary accents
  - **4D Pocket White / Midnight Pocket** (`#FAFBFD` / `#161E2B`) for calm, glare-free file lists
  - **Collar Crimson** (`#C81E2B` / `#FF7A85`) for destructive actions and alerts
  - **Ink Charcoal** (`#151D28` / `#EFF4FA`) typography, verified for **WCAG AA/AAA** contrast
- **Custom DoreFiles App Logo & Icon**: Bundled multi-resolution `.ico` (`16px`–`256px`), `.png`, and `.svg` logo assets embedded directly into `doremon-files.exe`.
- **Offline Doraemon Mascot & Bell Sound**: Draggable mascot in the corner with 30+ click roasts, spinning bamboo-copter loader, Quick Setup gadget reactions, and pitch-varied bell chimes (`Settings → Appearance → Mascot`).

## Core Features

- **Never waits on the disk**: Directory listing, icons, thumbnails, context menus, and file copies run off the UI thread so large folders or slow shares never freeze the window.
- **Tabs & Dual Panes**: Full multi-tab browsing with split-pane support and keyboard-first navigation.
- **Built-in Archive Browsing**: Open `.zip`, `.rar`, `.7z`, and `.tar` archives like regular folders.
- **Instant Preview (<kbd>Space</kbd>)**: Quick Look preview for images, code, documents, PDFs, and media.
- **High-Speed File Operations**: Multi-threaded copy engine and fast Recycle Bin operations.

## Download

Grab the latest pre-built Windows binary from [**Releases (v1.0.0)**](https://github.com/Ummad-mk/Doremon-Files/releases/tag/v1.0.0).

## Building from Source

### Prerequisites
- [Rust toolchain](https://rustup.rs/) (MSVC target on Windows)
- Visual Studio Build Tools (C++ workload + Windows SDK)

### Build & Run

```powershell
# Build release executable
cargo build --release -p rf-app --bin doremon-files

# Run tests
cargo test -p rf-app -p rf-win -p rf-core
```

To test without touching your main configuration:

```powershell
$env:DOREMON_FILES_CONFIG_DIR = "C:\temp\doremon-files-test"
$env:DOREMON_FILES_MULTI_INSTANCE = "1"
cargo run -p rf-app --bin doremon-files -- C:\some\folder
```

## License & Attribution

Licensed under the [MIT License](LICENSE). Built upon the open-source `rustyfiles` / `doremon-files` codebase by Gelen Medya.
