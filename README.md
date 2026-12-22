# MiniSpotlight

Ultra-lightweight native Win32 Spotlight-style application and file launcher written in **zero-dependency Rust**, powered by [Everything](https://www.voidtools.com/) native IPC (`WM_COPYDATA`).

## Features

- **Zero external crates** — pure Rust + direct Win32/COM bindings, compiles to a single compact `.exe`.
- **Sub-millisecond file search** — talks directly to Everything 1.4 / 1.5 over native `EVERYTHING_IPC_COPYDATA_QUERY2W` (no CLI subprocess spawning). Gracefully degrades to *Apps only* mode if Everything isn't running.
- **App-first ranking & frequency learning** — Start Menu `.lnk` apps rank first with exact, prefix, word-boundary, multi-token, and Unicode-safe subsequence fuzzy matching, boosted by local launch frequency (`counts.txt`).
- **Clean arrow-free icons** — resolves `.lnk` targets & exact icon indexes via Unicode `IShellLinkW` + `ExtractIconExW` + `SHGetImageList` on a `Condvar`-driven background STA thread (0% CPU / 0 wakeups when idle).
- **Smooth anti-aliased HiDPI UI** — custom 32bpp DIB backbuffer with signed-distance-field anti-aliased rounded borders, selection pills, badges, and magnifying glass icon, paired with native ClearType text.
- **Multi-monitor & Explorer-restart resilient** — opens centered on the monitor containing the mouse cursor and automatically restores its tray icon on `TaskbarCreated`.

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Alt + Space` | Toggle launcher |
| `Up` / `Down` or `Tab` / `Shift + Tab` | Navigate results |
| `Enter` | Launch selected app / open file or folder |
| `Ctrl + Enter` | Reveal item in File Explorer |
| `Ctrl + Shift + C` | Copy full path to clipboard |
| `Ctrl + Backspace` | Delete previous word |
| `Esc` | Hide and clear query |

## Requirements

- Windows 10 / 11 (x64)
- Optional (for instant file/folder search): [Everything](https://www.voidtools.com/) 1.4 or 1.5 running in the background (`Everything.exe -startup` with IPC enabled)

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
├── icons.rs       # Arrow-free shell icon extractor, Condvar STA worker, FIFO cache
├── render.rs      # Reusable 32bpp DIB backbuffer, SDF anti-aliasing, ClearType text
├── theme.rs       # Color palette & DPI-scaled layout metrics
└── win32.rs       # Minimal Win32/COM FFI bindings & RAII handle wrappers
```

## License

[MIT](LICENSE)
