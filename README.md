<p align="center">
  <strong>English</strong> | <a href="README.zh-CN.md">简体中文</a>
</p>

# MyShot

An ultra-lightweight Windows region screenshot & annotation tool written in pure Rust + native Win32 API.

- **Tiny Footprint**: ~344 KB standalone `.exe`, zero runtime dependencies
- **Ultra-Low Memory**: ~2–3 MB idle physical RAM in the system tray
- **Retina / High-DPI Native**: Embedded `PerMonitorV2` DPI manifest with full dynamic scaling (supports 4K / Retina / multi-monitor setups)
- **Zero Language Barrier**: Pure SDF anti-aliased vector icon toolbar & numeric dimension badge; tray menu and notifications automatically follow your Windows UI language (English / Chinese)

## Features

- **Global `F1` Hotkey**: Automatically falls back to a low-level keyboard hook (`WH_KEYBOARD_LL`) if `F1` is already occupied by another app
- **Region Selection & Annotation**:
  - **5 Tools**: Rectangle (default), Ellipse, Freehand Pen, Arrow, and Text (`T`, with full IME support)
  - **4 Colors**: Red, Yellow, Green, Blue
  - **Shortcuts**: Undo (`Ctrl+Z` / `↶`), Cancel (`ESC` / Right-click / `✕`), Confirm (`Enter` / `✓`)
- **Clipboard + Auto-Save**: Copies directly to the Windows clipboard and saves a PNG to `%USERPROFILE%\Pictures\Screenshots` (or any custom directory passed via CLI argument)
- **System Tray & Auto-Start**: Silent background tray icon (no console window), single-instance guard, right-click menu to toggle **Start with Windows** or open the save folder

## Download & Usage

Download `MyShot.exe` from [Releases](https://github.com/aladdin0414/MyShot/releases) and double-click to run — no installation required.

```powershell
# Run with default save folder (%USERPROFILE%\Pictures\Screenshots)
.\MyShot.exe

# Run with a custom save folder
.\MyShot.exe D:\Screenshots
```

## Build from Source

```powershell
cargo build --release
# Output: target\release\MyShot.exe
```

## License

[MIT](LICENSE)
