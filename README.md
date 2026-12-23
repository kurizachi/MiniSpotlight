# MiniSpotlight

Ultra-lightweight native Win32 Spotlight-style application and file launcher written in **zero-dependency Rust**, powered by [MiniIndex](https://github.com/kurizachi/MiniIndex) (`\\.\pipe\MiniIndex`) with automatic fallback to [Everything](https://www.voidtools.com/) IPC (`WM_COPYDATA`).

## Features

- **Zero external crates** — pure Rust + direct Win32/COM bindings, compiles to a single compact `.exe`.
- **Sub-millisecond file search** — connects to [MiniIndex](https://github.com/kurizachi/MiniIndex) over Named Pipe (`\\.\pipe\MiniIndex`) when running, automatically falls back to Everything 1.4 / 1.5 over native `EVERYTHING_IPC_COPYDATA_QUERY2W`, and gracefully degrades to *Apps only* mode if neither is available.
- **App-first ranking & frequency learning** — Start Menu `.lnk` apps rank first with exact, prefix, word-boundary, multi-token, and Unicode-safe subsequence fuzzy matching, boosted by local launch frequency (`counts.txt`).
- **Clean arrow-free icons** — resolves `.lnk` targets & exact icon indexes via Unicode `IShellLinkW` + `ExtractIconExW` + `SHGetImageList` on a `Condvar`-driven background STA thread (0% CPU / 0 wakeups when idle), with startup preloading for instant display.
- **Smooth anti-aliased HiDPI UI & shared theming** — custom 32bpp DIB backbuffer with signed-distance-field anti-aliased rounded borders, selection pills, badges, and magnifying glass icon, paired with native ClearType text and shared `%USERPROFILE%\.config\minishell\theme.ini` color presets.
- **Right-click context menu** — Open, Run as Administrator, Open Containing Folder, and Copy Path.
- **Multi-monitor & Explorer-restart resilient** — opens centered on the monitor containing the mouse cursor and automatically restores its tray icon on `TaskbarCreated`.

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Win` (via [MiniShell](https://github.com/kurizachi/MiniShell)) | Toggle launcher (`MiniSpotlightToggle` broadcast) |
| `Up` / `Down` or `Tab` / `Shift + Tab` | Navigate results |
| `Enter` | Launch selected app / open file or folder |
| `Ctrl + Enter` | Reveal item in File Explorer |
| `Ctrl + Shift + C` | Copy full path to clipboard |
| `Ctrl + Backspace` | Delete previous word |
| `Right-Click` | Context menu (Open, Run as Admin, Open Folder, Copy Path) |
| `Esc` | Hide and clear query |

## Requirements

- Windows 10 / 11 (x64)
- Optional (for instant file/folder search): [MiniIndex](https://github.com/kurizachi/MiniIndex) (`mini-index.exe --daemon` / `--service`) **or** [Everything](https://www.voidtools.com/) 1.4 / 1.5 (`Everything.exe -startup` with IPC enabled)

## Building

```powershell
cargo test
cargo build --release
```

The standalone binary is produced at `target/release/mini-spotlight.exe`.

## Project Structure

```text
src/
├── main.rs        # Entry point
├── app.rs         # Win32 window/edit procedures, state machine, tray icon, input
├── apps.rs        # Start Menu shortcut indexer, UTF-8 scoring, atomic counts.txt
├── everything.rs  # Everything IPC v2 client (WM_COPYDATA) & result ranking
├── mini_index.rs  # Async Condvar Named Pipe client for MiniIndex
├── icons.rs       # Arrow-free shell icon extractor, Condvar STA worker, FIFO cache
├── render.rs      # Reusable 32bpp DIB backbuffer, SDF anti-aliasing, ClearType text
├── theme.rs       # Color palette & DPI-scaled layout metrics
└── win32.rs       # Minimal Win32/COM FFI bindings & RAII handle wrappers
```

## License

[MIT](LICENSE)
