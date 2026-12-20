### What's Changed in v3.0.0
- **Fixed Stuck `Win` Key Bug**: Removed cached modifier flags (`WIN_DOWN`, etc.) from the keyboard hook so missed `KEYUP` events (e.g. `Win+L`, UAC, elevated windows) can never cause plain `V` to open the clipboard manager. Modifier state is now always read directly via `GetAsyncKeyState`.
- **Removed `Ctrl+Shift+V` Shortcut & Selection `C` Quick-Copy**: Dropped both shortcuts, the `WH_MOUSE_LL` mouse hook, and the floating selection copy badge for simpler, cleaner, lower-overhead input handling.
- **Versioning Reset**: Moved to clean semantic versioning starting at `v3.0.0` (next patch will be `v3.0.1`).
