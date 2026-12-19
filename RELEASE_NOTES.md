### What's Changed in v2.0.1
- **Vector Icons & Windows Typography**: Replaced all emoji characters (which rendered as missing-glyph boxes in `egui`) with custom crisp Neobrutalist vector icons drawn with `egui::Painter` and loaded native `Segoe UI` font on Windows.
- **Fixed UI Clipping & Auto-Sizing**: Floating pill bar now auto-resizes to fit all chips, borders, and drop shadows without clipping, and spawns centered near the bottom of the screen. Detailed window cards and segmented tab bar now fit cleanly without overflow.
- **Fixed Window Dragging**: Added a visible yellow 6-dot drag grip on both the floating pill bar and detailed flyout header (plus draggable title bar & spacer in the detailed window) using non-overlapping `StartDrag` handling.
