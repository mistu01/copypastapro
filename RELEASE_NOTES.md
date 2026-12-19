### What's Changed in v2.0.4
- **Added Compact / Expand Toggle on Floating Bar**: Added a `<` / `>` chevron button that collapses the pill bar to a compact state (showing only the drag grip, live 2FA code if active, and action buttons) or expands it back to show all clipboard chips. State persists via `floating_bar_collapsed`.
- **Fixed Live 2FA Dismiss Button (`×`)**: Removed the overlapping click hitbox on the green 2FA chip so clicking the `×` icon properly dismisses the live 2FA code instead of pasting it.
- **Polish**: Removed the redundant `"Drag to move"` tooltip on the 6-dot grip handle that overlapped the live 2FA chip.
