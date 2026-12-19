# Phase B Notes

** BUILD SUCCEEDED **

Phase B fix round 1: the requested generic Simulator build completed successfully
with Xcode 27.2. Full output is in `logs/build.log`.

- Both OpenDyslexic3 font files are bundled in the app target and registered through
  `UIAppFonts`. Body text uses OpenDyslexicThree-Regular; headings use
  OpenDyslexicThree-Bold, with Dynamic Type scaling through `relativeTo`.
- Navigation uses `horizontalSizeClass` and GeometryReader width: regular at
  1000 points or wider shows episodes, turns, and selected turn in three columns;
  regular from 700 to below 1000 shows two columns and pushes the selected turn;
  compact or below 700 uses a single navigation stack.
- The selected-turn view includes speaker, text, verification, play, pause,
  previous, next, and an auto-advance toggle. It observes playback selection directly.
- Verified both bundled font files match their repository originals and appear in
  the built app's font registration array. Runtime layout checks are left to the
  orchestrator; no simulator was launched.

- Built the universal iPhone and iPad target with Swift 6 and the iOS 27.2 SDK.
- The fixture test target reads all JSON files directly from `../../../remote/protocol/fixtures`.
- The fixture test bundle compiled successfully with `build-for-testing`; tests were not run.
- No simulator was booted and no app was installed.

# Phase C Notes

** BUILD SUCCEEDED **

The requested generic iOS Simulator build completed successfully. Full output is
in `logs/phase-c-build.log`; the compile-only fixture-test build is in
`logs/phase-c-test-build.log`.

- Added Codable bodies for every Phase C request, reply, and event fixture.
- The existing fixture test still enumerates and decodes every JSON file directly
  from `remote/protocol/fixtures`; the fixtures were not copied.
- The turn table now opens the Jobs sheet for planning, confirmation, live output,
  progress, cancellation, checkpoint listing, and confirmed restore.
- Successful cancel and restore commands are handled as no-reply operations, while
  asynchronous `busy` and `stale_plan` errors still reach the existing banner.
- No simulator was booted and no app was installed.
