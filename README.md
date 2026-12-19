# Mistus Copy Pasta

Fast, native Rust Windows clipboard manager, screenshot annotation tool, and 2FA TOTP authenticator.

## Features
- **Clipboard History (`Win+V` / `Ctrl+Shift+V`)** — instant search, auto-paste, dedicated **Pinned** tab, and multi-format image support.
- **Screenshot Overlay (`PrintScreen`)** — region capture with pen, highlighter, rectangle (outline / translucent / solid fill + intensity slider), arrow, undo, copy, and save.
- **Floating Pill Bar** — draggable, position-remembering bar with compact/expand toggle and live 2FA chip.
- **Quick Copy** — drag to select text and press `C`.
- **2FA Vault** — auto-detects TOTP keys, encrypted with Windows DPAPI.

## Download
[Latest Release](https://github.com/mistu01/copypastapro/releases/latest)

## Build
```sh
cd rust
cargo build --release
```

## License
[MIT](LICENSE.txt) · Code signing by [SignPath.io](https://signpath.io) ([Policy](CODE_SIGNING_POLICY.md))
