### What's Changed in v3.0.1
- **Max Pinned Entries Setting**: Added a **Max pinned entries** slider (`1..=50`, default `20`) in both the **Settings** tab and the top of the **Pinned** tab (showing `{total}/{max}` pinned count without deleting excess items if lowered).
- **Drag-and-Drop Reordering (Main Window & Pill Bar)**: Added drag-and-drop slot swapping for pinned cards in the **Pinned** tab (via the 6-dot grip or card body, with `Escape` to cancel) and for pinned chips in the **Floating Pill Bar**.
- **Separated Pinned Card Hitboxes**: Card body clicks/drags no longer overlap the `Pin`, `Pill`, and `Delete` icon buttons.
- **Database**: Added atomic `swap_pinned_slots()`, `swap_pill_pinned_slots()`, and `get_pinned_count()` helpers plus unit test coverage.
