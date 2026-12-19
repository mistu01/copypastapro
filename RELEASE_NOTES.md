### What's Changed in v2.0.0
- **Native Rust + egui Rewrite**: Rebuilt Mistus Copy Pasta in pure native Rust with `egui`/`eframe` for instant startup, dramatically lower RAM usage, and a compact ~8.2 MB standalone binary (no Python/Qt/WebView2 runtime required).
- **100% Data Compatible**: Seamlessly reads your existing `%APPDATA%\CopyPasta\copypasta.db` clipboard history, pinned slots, settings, and DPAPI-encrypted 2FA accounts.
- **Full Core Features**: Global `Win+V` / `Ctrl+Shift+V` / `PrintScreen` / quick-copy `C` hooks, floating pill bar, detailed manager (`History`, `Pinned`, `2FA`, `Settings`), screenshot annotation overlay, multi-format image clipboard (`CF_DIB`, `PNG`, `CF_HDROP`), and system tray integration.
- **CI/CD**: Switched GitHub Actions build and auto-release pipeline to Rust (`cargo test` + `cargo build --release` + Inno Setup).
