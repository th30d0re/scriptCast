# UI fix round 9: tent classification from real sensor values

Same rules as rounds 4–8. Owned: `PostureLayout.swift`, `Tests/PostureLayoutTests.swift`. No other files.

The operator captured the sensor HUD on the real Duo (`ui-fix9-hud-4/5/6.webp` in this folder):

| Shot | Pose | status | angle | division | gravity | classified | should be |
|---|---|---|---|---|---|---|---|
| 4 | half-open, inner display active (laptop/book) | partial | 103.0 | 0,436 669×80 (horizontal) | −0.99, −0.02, −0.13 | **tent** (wrong: the inner screen shows the tent light) | laptop |
| 5 | fully open, portrait | open | 180.0 | nil | — | flat | flat |
| 6 | real tent, viewer on the cover | partial | 61.9 | nil | 0.85, −0.09, 0.52 | tent | tent |

Conclusion from the data: in a real tent, the system puts the app on the **cover** display (division nil). Whenever a division is present, the app is on the inner display, which is book or laptop, never tent.

Rules:
- partial + division present → book (vertical division) or laptop (horizontal division). Never tent, whatever the gravity.
- partial + division nil → tent.
- closed + landscape gravity → tent, as in round 8.
- closed + portrait → folded.
- open → flat.

Drop gravity-based tent scoring for the division-present case. Keep gravity only for the closed-landscape rule and the hysteresis.

Add these exact rows as unit tests, plus the existing ones updated to match. Report `** TEST SUCCEEDED **` with the test count.
