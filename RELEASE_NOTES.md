### What's Changed in v1.3.41
- The detailed clipboard and pill bar now use the original image file if the cached copy is unavailable. If neither loads, the app warns you and skips the paste.
- Selecting an image no longer adds it back to history. You can still paste the same image again with `Ctrl + V`.
- Automatic paste waits for the target window to regain focus before sending `Ctrl + V`.
