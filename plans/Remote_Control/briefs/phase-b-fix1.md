Phase B fix round 1. Same prohibitions: no git, no edits outside apple/ScriptCastRemote/, no ATS keys, no simulators, no device-model checks.

The build succeeds and the fixture decoder is fine. Two required pieces are missing:

1. The app font is Avenir Next in Sources/Views/Design.swift. Register and use ui/assets/fonts/OpenDyslexic3-Regular.ttf and OpenDyslexic3-Bold.ttf. Add both files to the app target. Use the Regular face for body text and Bold for headings. Keep Dynamic Type via relativeTo.

2. ContentView is a two-column NavigationSplitView and there is no selected-turn column. Make it three columns when the horizontal size class is regular and the available width is at least 1000 points: sidebar = episode list, content = turn table, detail = the selected turn (speaker, text, verification, play, pause, next, previous, auto-advance). From 700 up to 1000 points in a regular size class, show two columns (episodes and turns) and push the selected turn. In a compact horizontal size class, use a single stack. Decide this from horizontalSizeClass and a GeometryReader width. Do not name iPhone, iPad, or Duo.

Rebuild with the same xcodebuild command and put the new ** BUILD ** line in NOTES.md. Do not stop while the build is still running.
