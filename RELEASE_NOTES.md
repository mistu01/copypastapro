### What's Changed in v2.0.8
- **Separate Pinned Items from Main History**: Items pinned to the dedicated **Pinned** tab no longer appear inside the main **History** tab (`get_history()` now filters `WHERE is_pinned = 0`).
