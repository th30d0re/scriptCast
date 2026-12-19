# UI fix round 28: choppy open/close animation of the expanded player

No git, no simctl; log `apple/ScriptCastRemote/logs/ui-fix28-build.log`. Evidence: `ui-fix28-transition-8fps.png` (operator's Duo cover recording at 8 fps, read left to right, top to bottom. Opening is around frames 7–10, closing around frames 18–20).

Two problems:

1. **Dark flash.** On the frame before the expanded player opens, the whole list underneath turns dark (frame 7). The expanded player uses `.preferredColorScheme(.dark)`, which applies to the whole window while it is presenting. Replace it with `.environment(\.colorScheme, .dark)` on the expanded player's own content, so the presenting screen never changes scheme. Check every other place that calls `preferredColorScheme` and do the same.
2. **Jumpy transition.** Opening goes mini player → a half-drawn dark card → the full player in about 3 frames, and closing shows a half-transparent overlay instead of a smooth zoom back.
   - The zoom (`matchedTransitionSource` / `.navigationTransition(.zoom)`) must use the mini player's glass shape as its source, and must not be inside a container that re-renders during the transition.
   - Move the heavy first-frame work off the transition:
     - the spectrogram FFT must be computed off the main thread and cached per turn;
     - the waveform peaks come from the existing cache;
     - the `ViewThatFits` text sizing should measure the fitting size once, or after the transition has finished.
   - Draw the backdrop with a plain dark gradient first, and fade the spectrogram in after the transition ends (about 0.25 s).
   - Make sure nothing changes the `.id()` of the player or its source during the transition.
   - The swipe-down dismiss must run the zoom back into the mini player (the system's interactive zoom dismiss). Remove any custom opacity overlay.

Apply this to every pose that opens the expanded player (Duo folded, landscape, book; iPad).

Acceptance: `** BUILD SUCCEEDED **`, all tests pass, `grep -rn preferredColorScheme Sources` is empty or justified, report the changes.
