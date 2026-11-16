# UI audit 1 — implemented code vs Figma (2026-11-16)

Build: `** BUILD SUCCEEDED **` (1 warning). Checked live against the running server on the iPhone Duo simulator (cover screen, iOS 27.3) and the iPad Pro 13 (M5) in landscape. Figma references are the PNGs in `../figma/`.

## iPhone Duo cover screen (ref `iphone-duo/189-1971`, `191-5769`)

| # | Area | Figma | App now | Severity |
|---|---|---|---|---|
| D1 | Mini player size | One compact card: speaker · turn on one line, text one line, full-width waveform under both, filled accent play circle + skip-forward (`»`) | Tall capsule (≈25% of screen); speaker/turn wraps to 2 lines; waveform squeezed under the title only; plain glass buttons | high |
| D2 | Mini player overlap | Sits below the content card; content ends above it | Floats over list rows and reading text; last rows/words hidden underneath | high |
| D3 | Detail header | `‹ Turns / 004 … of 392` on a surface card; Edit text button | Nav title "Selected turn", big "Turn 000" header, no card, no Edit text | high |
| D4 | Reading text size | ~24 pt, 3–4 words per line, current word accent colour + underline | `.largeTitle` OpenDyslexic, 2–3 words per line, content runs off the screen; current word on a pale box | high |
| D5 | Turn rows | Row shows speaker chip, index, text preview, duration | Rows show a spinner instead of text until scrolled/selected; text preview missing on first paint | medium |
| D6 | Expanded player layout | Previous turn dimmed at top; current turn bold with accent current word; next turns dimmed; waveform **above** the scrubber near the bottom; transport row: prev, −15, big white play circle, +15, next; no glass card | Waveform at the top; no previous/next lyrics visible; current text huge and cut; transport in a glass card overlapping the text; no ±15; small glass buttons | high |
| D7 | Expanded backdrop | Visible spectrogram cells (Duplex style), blurred, dark navy | Smooth blobs; no visible cell grid | medium |
| D8 | Expanded title | No nav title; only a grabber | "Now playing" nav title + chevron button in the bar | low |

## iPad landscape (ref `ipad/189-1955`)

| # | Area | Figma | App now | Severity |
|---|---|---|---|---|
| P1 | Tab bar | No tab bar on iPad; Settings and Pair live in the header `•••` glass capsule | System top tab bar (Episodes / Projects / Settings) plus a separate gear button in the header — Settings twice | high |
| P2 | Header | Title + login line on the left; one glass capsule on the right: Connected pill · Mac name · `•••` | Endpoint URL as subtitle (very long); separate Connected pill, QR button, gear button | medium |
| P3 | Columns | Three cards: Episodes 260 pt, Turns ≈ 400 pt, Detail fills; each column a rounded surface card on the canvas | Episodes column cramped (stats wrap "96 / turns"); plain columns with no cards; a `•••` "More actions" in every column (three of them) | high |
| P4 | Detail pane | Turn header, speaker chip + duration, reading text, Up next, Edit text, Audio source, Jobs card bottom | Not verified with a selected turn in this pass; empty state shows | — |
| P5 | Mini player | Full-width bar along the bottom spanning all columns, waveform under the text, transport on the right | Not shown until a turn plays; same oversized capsule as D1 when it does | high |

## Keep as is

- OpenDyslexic 3 is the app font on purpose (Phase B fix round 1). Keep it; size the text down instead.
- Cover-screen system bar: tabs at the bottom, `•••` in the button group, camera at the top — correct now.
- Posture plumbing (`PostureLayout`, reserved regions, debug override) — not re-checked here, out of scope for this round.
