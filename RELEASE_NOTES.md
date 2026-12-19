### What's Changed in v2.0.5
- **Remember Floating Bar Position**: Persists `floating_bar_x` / `floating_bar_y` when dragging so minimizing and restoring (or restarting) always reopens the pill bar at its exact last position.
- **Removed Trailing Black Space**: Sized the floating pill bar viewport tightly to its true inner content width instead of the stretched panel rect.
- **Reduced Flickering**: Passed the live computed bar size into `ViewportBuilder` instead of resetting to a hardcoded width every frame, and relaxed the idle repaint interval.
- **Vector Icons on Screenshot Toolbar**: Replaced all text labels (`Select`, `Pen`, `Hi-Lite`, `Rect`, `Arrow`, `Undo`, `Copy`, `Save`, `Cancel`) with crisp Neobrutalist vector icons and hover tooltips.
