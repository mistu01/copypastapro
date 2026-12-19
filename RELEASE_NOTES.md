### What's Changed in v2.0.9
- **Smoother Dragging & Screenshot Mode**: Debounced SQLite window-position writes (no disk I/O mid-drag), eliminated extra screenshot buffer cloning (`NEAREST` 1:1 texture), and paused the floating bar viewport while capturing/annotating screenshots.
- **Faster Toasts**: Shortened toast duration from `2.4s` to `0.9s`.
- **Fixed `Win+V` Triggering Start Menu**: Masked the `Win` key with unassigned `VK 0xE8` when intercepting `Win+V` so releasing `Win` no longer pops up the Windows Start Menu.
- **Remember Detailed Window Position**: Persists `detailed_window_x` / `detailed_window_y` and defaults to the **right side** of the screen when no saved position exists.
