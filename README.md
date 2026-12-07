# YT Lite

Lightweight YouTube search + playback client in Rust (egui). Targets Windows 8.1.
Search is done by `yt-dlp`, playback by `mpv`.

## Setup (بعد البناء)
Put these next to `yt-lite.exe` (or in a `tools` folder):

- `yt-dlp.exe`  (use a build that runs on your Windows version)
- `mpv.exe`     (+ its dlls if needed)

Run `yt-lite.exe`, type a query, press Enter, click Play.
Pick the max quality from the dropdown (lower = lighter on old PCs).

## Build
Push to GitHub. The `build` workflow compiles with Rust 1.77.2 (last version supporting Windows 8.1)
and uploads `yt-lite-win.zip` as an artifact. Push a tag like `v0.1.0` to publish a Release.

Local: `rustup toolchain install 1.77.2` then `cargo +1.77.2 build --release`

## Notes
- Arabic titles are shown with Tahoma but egui doesn't join/reorder Arabic letters, so they may look disconnected.
- For personal use. Downloading/streaming via yt-dlp may violate YouTube's Terms of Service.
