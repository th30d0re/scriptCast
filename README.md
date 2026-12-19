<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="assets/logo-light.svg">
    <img alt="scriptCast logo" src="assets/logo-light.svg" width="420">
  </picture>
  <p>Compile markdown scripts into deterministic speech, 4K and vertical video, and Ableton, FCPXML, and Logic sessions.</p>
  <p>
    <a href="https://github.com/th30d0re/scriptCast/releases"><img src="https://img.shields.io/github/v/release/th30d0re/scriptCast?sort=semver&style=flat-square" alt="Latest release"></a>
    <a href="LICENSE"><img src="https://img.shields.io/github/license/th30d0re/scriptCast?style=flat-square" alt="License"></a>
    <a href="https://www.python.org/downloads/"><img src="https://img.shields.io/badge/Python-3.11+-blue?style=flat-square" alt="Python 3.11+"></a>
    <img src="https://img.shields.io/badge/Platform-Apple%20Silicon%20(macOS%20arm64)-lightgrey?style=flat-square" alt="Apple Silicon">
    <img src="https://img.shields.io/badge/Engines-Kokoro%20%C2%B7%20Chatterbox%20%C2%B7%20OmniVoice%20%C2%B7%20Phonon%20%C2%B7%20Tone%20%C2%B7%20ElevenLabs-orange?style=flat-square" alt="Engines">
  </p>
  <p><a href="https://scriptcast.eocon.tech"><b>scriptcast.eocon.tech</b></a></p>
  <p>
    <a href="#philosophy-the-biological-diffusion-layer">Philosophy</a> ·
    <a href="#desktop-app">Desktop app</a> ·
    <a href="#ios-and-ipados-app">iOS &amp; iPadOS app</a> ·
    <a href="#video-pipeline">Video pipeline</a> ·
    <a href="#quickstart">Quickstart</a> ·
    <a href="#how-it-works">How it works</a> ·
    <a href="#commands">Commands</a> ·
    <a href="#configuration">Configuration</a> ·
    <a href="#license">License</a>
  </p>
</div>

scriptCast compiles a markdown script into per-turn speech audio, programmatic video timelines, and native DAW sessions (Ableton Live, Final Cut Pro, and Logic Pro). Each speaker turn is synthesized by its configured engine — MLX Kokoro, MLX Chatterbox, OmniVoice, Phonon, Qwen3 Tone, or ElevenLabs — verified on-device with Whisper and Phonon-2 ensembles, and locked to a single canonical clock (`episode_manifest.json`) that drives both audio mixing and frame-accurate video assembly.

<table>
  <tr>
    <td>🗣️<br><b>Per-speaker engines</b><br>Kokoro, Chatterbox, OmniVoice, Phonon, Tone, ElevenLabs</td>
    <td>🎬<br><b>Deterministic video</b><br>4K landscape, 1080×1920 cards, and Craft CLI timelines</td>
    <td>🕵️<br><b>Whisper &amp; ensemble QA</b><br>With heteronym stress and cinetic checks</td>
  </tr>
  <tr>
    <td>🔄<br><b>Closed-loop repair</b><br>Re-synthesizes failed turns in place</td>
    <td>⏱️<br><b>Content-addressed</b><br>Re-time or edit single turns without full re-renders</td>
    <td>🎛️<br><b>DAW &amp; NLE exports</b><br>To Ableton Live, Final Cut Pro, and Logic Pro</td>
  </tr>
</table>

> [!IMPORTANT]
> scriptCast requires Apple Silicon. The MLX engines run on arm64 only, and the entry point checks the machine architecture and exits on anything else.

> [!NOTE]
> The name `scriptcast` on PyPI belongs to an unrelated project. Install from the GitHub tag, release wheel, or clone and install from source.

> [!WARNING]
> ElevenLabs renders spend your ElevenLabs account credits.

> [!TIP]
> The header timestamp is a source reference. Inter-turn spacing comes from the `--gap-ms` render flag, and a turn's identity (`turn_id`) is a hash of speaker and text, so re-timestamping a script re-synthesizes nothing.

## Philosophy: The Biological Diffusion Layer

Probabilistic pixel-diffusion models treat video generation as an opaque, frame-by-frame lottery where changing a single line or visual cue requires regenerating the entire scene. scriptCast treats audio-visual production as **deterministic code compilation** on a local Apple Silicon execution substrate:

- **Markdown as Source Code:** Structured dialogue (`scripts/*.md`), inline prosody directives (`[tone:…]`, `[pause:…]`, archival `[clip:…]` splices), and shot specifications (`shotspec`) compile into a content-addressed manifest (`episode_manifest.json`).
- **Granular, Byte-Preserving Iteration:** Every turn is fingerprinted by `turn_id` (`render_state.json`). Modifying a sentence (`--detect-changes` / `--precision-insert`) or adjusting pacing (`--gap-ms`) recompiles only the affected turn while leaving every approved WAV segment and visual cue untouched.
- **The Human as the Iterative Denoiser:** The human operator holds full editorial authority over narrative pacing, semantic emphasis, and visual timing across passes. Local neural voices serve as rapid vocal prototypes while shaping the timeline; at any point, the operator can record live microphone takes directly into individual turns inside `scriptcast-ui` or export the locked timeline to Ableton Live and Logic Pro.
- **Sovereign Local Substrate:** Latency-critical UI, text chunking, loudness metering, spectral dialogue carving, and effects chains run as standalone memory-safe Rust binaries (`scriptcast-ui`, `scriptcast-chunk`, `scriptcast-fx`, `scriptcast-media`, `scriptcast-tone`) alongside offline Apple Silicon models.

Read the full architectural paper in [docs/biological-diffusion-layer.md](docs/biological-diffusion-layer.md).

## Desktop app

The native macOS app is `scriptcast-ui`, a Rust window. It opens a project, lays every turn on a 60 Hz timeline and waveform mesh, previews synchronized silent video shots on the playhead, plays the rendered audio, records live human takes, and edits voices, clips, and pronunciations. Synthesis runs through the project tools.

<p align="center">
  <a href="assets/readme/app-tour.mp4"><img src="assets/readme/app-tour.gif" alt="Tour of scriptcast-ui on a 671-turn episode: stepping through turns, then the Notes, Verify, and Jobs tabs" width="100%"></a>
</p>

A tour of a real 671-turn, 168-minute episode: stepping through turns, then the Notes, Verify, and Jobs tabs. Click it for the video.

![A real 671-turn episode: the selected turn and its script on the left, the chat transcript with a verification failure opened inside its bubble on the right, and the waveform timeline below](assets/readme/app-transcript.png)

The episode window. The transcript reads as a conversation, one bubble per turn. Verification sits on the turn it checks: when the checker hears something other than the script, the heard text opens inside the bubble with **Sounds right** and **I heard...** buttons for your own verdict. The side panel is the turn you have selected, with read-along highlighting while it plays.

![Notes tab of a real episode: 37 open review notes with timestamps, the turn's line, and Done, Edit, and Delete buttons](assets/readme/app-notes.png)

Review notes. Press **N** anywhere to drop a note at the playhead. Hold **N** to dictate it with on-device Phonon speech recognition; the microphone records only while the key is down and playback stays paused. Each note keeps its timestamp, turn, and speaker, and shows as a marker on the timeline. The Notes tab lists open notes, and **Send open notes** hands them to a CLI agent (Claude, Codex, Kimi, Gemini, or Cursor) as one batch.

![The verification inspector for a selected turn: the expected text, the heard text, and the stress and repetition checks](assets/readme/app-verify.png)

The Verify tab. For the selected turn it shows the score, the expected and heard text side by side, and the stress and repetition checks, with **Regenerate selected**, **Repair**, and **Verify again** one click away.

![The assistant sidebar open beside the transcript](assets/readme/app-assistant.png)

The assistant sidebar sits behind **Settings > Experimental**. It queues requests for the router that will route script and render edits.

![Project voices: a speaker list and the selected speaker's engine, reference audio, and speed](assets/readme/app-voices.png)

The project window. Each speaker has an engine, a voice or a reference clip, and a speed.

Also in the app:

- **Review supercut:** verify only the turns that changed since the last pass, without a full verification run.
- **Regenerate and re-time:** regenerating a turn redoes its word timings, and the picture follows the new clock.
- **Live refresh:** the open episode reloads when its files change on disk.
- **Resizable picture and full screen:** the video pane resizes, and Note and Dictate work in full screen.
- **Final Cut Pro export:** one button writes the timeline, with audio clips named by turn and speaker, and opens it in Final Cut Pro.
- **OLED theme:** true black window, Lexend type, and one accent per state.

Apple Silicon builds are on the [releases page](https://github.com/th30d0re/scriptCast/releases). Unzip `scriptCast.app`, move it to Applications, and open it. The first time, if macOS blocks an unidentified developer, right-click the app and choose Open.

To build it yourself:

```bash
cargo build --release --manifest-path ui/Cargo.toml
# ui/target/release/scriptcast-ui
```

## iOS and iPadOS app

scriptCast Remote is the companion app for iPhone and iPad. It pairs with scriptCast on your Mac and follows the open episode turn by turn. You can play, pause, skip by 15 seconds or by turn, scrub the waveform, and edit a turn's text from your phone or tablet. On iPad, the turn list and the selected turn sit side by side.

To pair, scan the QR code that scriptCast shows on the Mac. The phone or tablet and the Mac reach each other over [Tailscale](https://tailscale.com), so install Tailscale on both and sign in to the same tailnet.

More at [scriptcast.eocon.tech](https://scriptcast.eocon.tech).

## Video pipeline

Every visual target in scriptCast locks directly to `episode_manifest.json` (`turns[].start_ms` and `turns[].end_ms`), eliminating audio-video clock drift across edits:

<p align="center">
  <a href="assets/readme/video-kit.mp4"><img src="assets/readme/video-kit.gif" alt="Four Remotion stage-kit components: a definition card, a stick figure, a sorting field, and a question header" width="80%"></a>
</p>

- **Shot specifications (`scriptcast-shotspec`):** Resolves Markdown shot lists, URL/card citations, and optional manuscript references (`--book`, `--repo`) against script turn order into exact manifest timestamps.
- **Programmatic Remotion cards & vertical video (`scriptcast-video`):** Emits a typed JSON timeline (`video/src/timeline/timeline.schema.json`) and renders data-driven cards, manifest-cached Quiver SVG artwork (`scriptcast-video svg`), and archival video excerpts with runtime safe-zone overflow guards at `1080×1920` (Shorts), `1920×1080` (YouTube), or `3840×2160` (YouTube 4K). See [docs/timeline.md](docs/timeline.md).
- **Landscape 4K assembly (`scriptcast-youtube`):** Cuts a `16:9` picture track onto the episode clock at exact frame boundaries (`round(start_ms / 1000 × fps)`), defaulting to `3840×2160` (`1920×1080` and `960×540` supported). `figcraft` renders one still per beat via `figcraft-cli`; `conform` fits external video footage; `cut` lays episode dialogue under a segment. `scriptcast-ui` previews these silent runs on the playhead at 1080p or 720p.
- **Craft CLI interchange (`scriptcast-craft` & `scriptcast-captions`):** `scriptcast-craft cue` generates a `1080×1920`, 30 fps cue sheet from the manifest clock; `scriptcast-craft timeline` places silent plates from `filmcraft-cli`, `effectcraft-cli`, `vectorcraft-cli`, and `designcraft-cli` onto an FCPXML 1.10 timeline alongside script-aligned JSON, SRT, and WebVTT captions.

## Quickstart

**1. Install**

```bash
# From the release tag, with the verification tools:
pip install "scriptcast[verify] @ git+https://github.com/th30d0re/scriptCast@v0.1.0"

# Or from a clone:
git clone https://github.com/th30d0re/scriptCast.git && cd scriptCast
pip install -e .
```

Optional extras (combine them as `[verify,elevenlabs]`):

```bash
pip install -e ".[verify]" # mlx-whisper, for scriptcast-verify and friends
pip install -e ".[elevenlabs]" # the ElevenLabs engine
```

The release page also carries a wheel and an sdist for `pip install scriptcast-0.1.0-py3-none-any.whl`.

ffmpeg handles archival clip decoding, reference extraction, and episode stitching, so install it too (`brew install ffmpeg`).

ElevenLabs renders read the API key from the `ELEVENLABS_API_KEY` environment variable.

OmniVoice pins torch 2.8 against this package's MLX stack, so it runs out of process in its own virtualenv:

```bash
python3 -m venv .venv-omnivoice
.venv-omnivoice/bin/pip install torch==2.8.0 torchaudio==2.8.0 omnivoice
```
The engine locates the interpreter through the `omnivoice_python` project key (default `.venv-omnivoice/bin/python`, relative to the project root). The worker starts with the project root as its working directory, so relative `reference_audio` paths in the voices file resolve against the project root.

**2. Create a project**

Create a project directory with a minimal `scriptcast.toml`, a `voices.yaml` for your speakers, and a `scripts/ep01.md` script.

```bash
cat << 'EOF' > scriptcast.toml
voices = "voices.yaml"
outputs = "outputs"
EOF

cat << 'EOF' > voices.yaml
speakers:
  host_name:              # the id of "Host Name": lowercased, spaces as underscores
    name: "Host Name"
    engine: "mlx_kokoro"
    kokoro_voice: "am_adam"
    lang_code: "a"
    speed: 1.0
EOF

mkdir -p scripts
cat << 'EOF' > scripts/ep01.md
Host Name (00:00)
Welcome to the first episode.

Host Name (00:05)
Let's get started.
EOF
```

**3. Render and Verify**

The full loop, from script to checked episode:

```bash
# 1. Render: parse, synthesize, post-process, lay out the timeline.
scriptcast --transcript scripts/ep01.md --episode-id ep01

# 2. Verify: transcribe every segment with on-device Whisper and score it
#    against the script. Heteronyms also get a phoneme stress check.
scriptcast-verify outputs/ep01 --transcript scripts/ep01.md

# 3. Repair: re-synthesize the turns that failed and re-check, until they
#    pass or hit --max-passes. The final pass relays the timeline.
scriptcast-repair outputs/ep01 --transcript scripts/ep01.md \
    --voices voices.yaml --episode-id ep01

# 4. Relayout: re-time the episode (uniform gaps, positions recomputed from
#    the audio on disk) without re-synthesizing anything.
scriptcast-relayout outputs/ep01 --gap-ms 350

# 5. Stitch: one MP3 matching the manifest timeline.
scriptcast-stitch outputs/ep01

# 6. Turn index: TURN_INDEX.csv, an editor's lookup table for the episode.
scriptcast-turn-index outputs/ep01 --transcript scripts/ep01.md
```

## How it works

```mermaid
flowchart TD
    A["markdown script + shotspec"] --> B["parse turns and inline tags"]
    B --> C{"per-speaker engine"}
    C -->|"Kokoro"| D["post-process + Rust DSP"]
    C -->|"Chatterbox"| D
    C -->|"OmniVoice worker"| D
    C -->|"Phonon"| D
    C -->|"Tone worker"| D
    C -->|"ElevenLabs"| D
    C -->|"archive clip"| D
    D --> E["timeline + render_state.json"]
    E --> F["episode_manifest.json"]
    F --> G["DAW exports (Ableton .als, FCPXML, Logic)"]
    F --> V["Video (scriptcast-video, scriptcast-youtube, scriptcast-craft)"]
    F --> H["verify (Whisper + Phonon-2 ensemble)"]
    H --> I["repair"]
    I -.-> C
    I --> J["relayout"]
    J --> K["stitch + mix"]
    K --> L["turn index + captions"]
```

## Commands

<details><summary>Useful render flags</summary>

`--dry-run` (parse and manifest only), `--json-out`, `--progress-jsonl`, `--resume`, `--export-only`, `--overwrite`, `--gap-ms`, `--regenerate-turns 5,10-15`, `--precision-insert`, `--detect-changes`, `--fcpxml`, `--logic` / `--logic-dry-run`, `--skip-als`, `--ableton-project-als`, `--tail-ms`, `--speech-threshold`, `--no-trim`, `--max-turns`, `--sample-seconds`.

</details>

| Command | Purpose |
|---|---|
| `scriptcast` | Render a markdown script to per-turn speech and lay out the timeline and exports. |
| `scriptcast-verify` | Transcribe every rendered segment and compare it to the text it was given. |
| `scriptcast-repair` | Verify a rendered episode and re-synthesize whatever fails, until it passes. |
| `scriptcast-relayout` | Re-time a rendered episode without re-synthesizing any audio. |
| `scriptcast-stitch` | Stitch a rendered episode into one MP3 that matches the manifest timeline. |
| `scriptcast-export` | Export FCPXML, inspect script turns/tags/speakers, or atomically apply structural script edits. |
| `scriptcast-retime` | Recompute an episode script's timestamps from the measured audio in the rendered manifest. |
| `scriptcast-turn-index` | Write TURN_INDEX.csv for a rendered episode. |
| `scriptcast-outliers` | Flag turns whose rendered audio does not match the text it was given. `--json` prints one object of outliers. |
| `scriptcast-stress` | Check that rendered heteronyms were spoken in the reading the script needs (judge one heteronym in one WAV). `--json` prints one object. |
| `scriptcast-stutter` | Find repeated runs of three or more phonemes inside words. Accepts the WAVs of one text plus `--text`, or a JSON `--manifest`; `--json` prints one object. |
| `scriptcast-clip` | Cut an archival excerpt by naming its first and last words. `--words-json` prints word timings; `--json` registers and prints the entry. |
| `scriptcast-reference` | Turn a raw recording into a voice reference clip and its exact transcript. `--candidates-json` lists sentence runs; `--json` writes an exact span. |
| `scriptcast-audition` | Score a candidate reference clip on how reliably it clones (render candidate references against a speaker). `--json` requires `--keep` and prints the scores. |
| `scriptcast-calibrate` | Find a spelling that makes the TTS engine say a heteronym the intended way. `--json` requires `--keep`; `--write` saves the winner. |
| `scriptcast-project` | Show, validate, edit, or `init` project configuration: voices, clips, pronunciations, accepted hearings, speaker rates, and `scriptcast.toml`. |
| `scriptcast-verify-ensemble` | Second opinion on turns Whisper failed, using Phonon-2 beside Whisper. |
| `scriptcast-review` | Record a human decision on a disputed turn, and the hearings you accept. |
| `scriptcast-review-stats` | Summarize `review_log.jsonl` and `accepted_hearings.yaml`. |
| `scriptcast-refit` | Remeasure existing WAVs and update the manifest without re-synthesizing. |
| `scriptcast-captions` | Word timings for on-screen captions, aligned to the script rather than raw recognition. |
| `scriptcast-word-timings` | Read-along timings from the rendered WAVs. |
| `scriptcast-clip-transcribe` | Ensemble transcript for an archival clip turn. |
| `scriptcast-mix` | Mix quiet overlays and per-turn gain on top of a stitch. The original MP3 is left as it is. |
| `scriptcast-video` | Render the vertical episode from the manifest: cards, excerpts, and stills. |
| `scriptcast-shotspec` | Turn a markdown shot list into timings on the episode clock. |
| `scriptcast-craft` | Cue sheet, and an FCPXML picture timeline, from an episode that is already rendered. |
| `scriptcast-youtube` | Cut a 16:9 picture onto the manifest clock. The default is 3840×2160; 1920×1080 and 960×540 remain. `figcraft` draws one still per beat; `cut` lays the episode audio under a segment. |
| `scriptcast-tapestop` | Tape-stop the stitched episode. |
| `scriptcast-tapefx` | Tape-stop, rewind, and replay, cut from a source video. |

## Configuration

<details><summary>Project configuration details</summary>

A project is a directory containing a `scriptcast.toml`. The project root is `$SCRIPTCAST_PROJECT` when that environment variable is set, otherwise the nearest directory at or above the current working directory that contains a `scriptcast.toml`, otherwise the current working directory. Every key is optional; every relative path anchors at the project root. An unknown key raises an error that lists the known keys. See `examples/scriptcast.toml` for a fully commented configuration.

| key | default | what reads it |
|---|---|---|
| `voices` | `voices.yaml` | `scriptcast` (default for `--voices`), `scriptcast-calibrate` |
| `pronunciations` | `pronunciations.yaml` | pronunciation steering for heteronyms; written by `scriptcast-calibrate --write` |
| `speaker_rates` | `speaker_rates.json` | `scriptcast-retime`, `scriptcast-outliers` |
| `clips` | `archive/clips.yaml` | the archival clip registry (`scriptcast/archive.py`); written by `scriptcast-clip` |
| `clip_sources` | `archive/sources` | `scriptcast-clip` copies source recordings here |
| `references` | `voices/candidates` | `scriptcast-reference` writes reference WAVs and `reference_texts.json` here |
| `scripts` | `scripts` | `scriptcast-calibrate` mines real sentences here |
| `outputs` | `outputs` | `scriptcast` (default for `--out-dir`), `scriptcast-calibrate` |
| `omnivoice_python` | `.venv-omnivoice/bin/python` | the OmniVoice engine |

`scriptcast-project init --root PATH` writes `scriptcast.toml` containing only `# scriptCast project settings. Every key is optional; see the README Configuration table.` when that file is absent, then prints `show --json`. If `scriptcast.toml` already exists, `init` exits 2 and leaves it untouched.

`set_speaker`, `set_clip`, and `set_entry` take the complete mapping. A key absent from the op is removed. A key whose value is unchanged stays byte-identical, including its quoting. `show --json` puts every key from the file on each speaker, clip, and pronunciation entry under `fields` (clips and pronunciations also keep their existing convenience keys).

</details>

## Script format

<details><summary>Script layout and tags</summary>

A script is a markdown file of speaker turns. A turn is a header line followed by body lines:

```
Display Name (MM:SS)
Body text on the following lines.
```

The parser enforces these rules:
- The header is exactly `Display Name (MM:SS)`. Keep markdown bold off the header line; the header pattern anchors on the closing parenthesis at end of line, so a bolded header matches nothing.
- The speaker id is the display name lowercased with spaces as underscores (`Host Name` becomes `host_name`). Every speaker id in the script needs an entry in the voices file.
- Every body line is spoken. Stage directions and production cues get read aloud, so keep them out of the script.
- Text before the first header is skipped with a warning, so a title line at the top of the file is safe.
- Markdown emphasis (`*`, `**`, `_`, `__`) is stripped outside tags. Tag contents keep their characters.

Four tags are recognized inside a turn body:
- `[pause:800ms]` — silence of the given length in milliseconds.
- `[beat]` — a 400 ms pause.
- `[clip:id]` — plays the registered archival excerpt `id` in place of synthesis (see the clips registry below). The text after the tag is the excerpt's verbatim transcript; captions show it and verification checks the audio against it.
- `[emphasis]` and `[tone:...]` — annotations. They are logged and carried in the turn text; a turn marked `[emphasis]` renders from the speaker's expressive reference on engines that have one (OmniVoice).

Any other bracketed tag falls through and is spoken verbatim.

</details>

## Voices

<details><summary>Voice configuration</summary>

The voices file (`voices.yaml` by default, or `--voices`) maps speaker ids to engines under a top-level `speakers` mapping. The supported engines are `kokoro` (alias `mlx_kokoro`), `phonon`, `tone`, `elevenlabs`, `mlx_chatterbox`, `omnivoice`, and `archive`. `name`, `character_profile`, and `speed` (default 1.0) apply to every engine.

```yaml
speakers:
  host:
    name: "Host"
    engine: "mlx_kokoro"
    kokoro_voice: "am_adam"       # required for kokoro/mlx_kokoro
    lang_code: "a"                # required for kokoro/mlx_kokoro
    speed: 1.0

  guest:
    name: "Guest"
    engine: "mlx_chatterbox"
    reference_audio: "voices/candidates/guest_reference.wav"  # required
    exaggeration: 0.0             # optional, default 0.0
    temperature: 0.6              # optional, default 0.6
    cfg_weight: 0.7               # optional, default 0.7

  narrator:
    name: "Narrator"
    engine: "elevenlabs"
    elevenlabs_voice_id: "XXXXXXXXXXXXXXXXXXXXXX"  # required

  reader:
    name: "Reader"
    engine: "phonon"
    phonon_voice: "emma"          # a Phonon catalog name, or a .safetensors path

  designed:
    name: "Designed"
    engine: "tone"
    instruct: "Warm baritone, measured studio cadence"  # required for tone
```

Phonon is Gradium's on-device model, through the `ptts` package (installed with scriptCast). `phonon_voice` is either a name from the Phonon catalog or a `.safetensors` clone made with Phonon's clone-voice tool, as a path relative to the project root. The model (`hf://gradium/phonon-31m-en`) downloads on first use and runs in-process on CPU. The same text and voice always produce the same take. Set `SCRIPTCAST_PHONON_SEED` to an integer for one run when you need a different take.

For OmniVoice, `reference_audio` and its word-for-word transcript `reference_text` are both required. The expressive pair (`reference_audio_expressive` / `reference_text_expressive`) is optional and must be declared together; a turn marked `[emphasis]` renders from it. `speed` scales the duration estimate OmniVoice derives from the reference clip. See `examples/voices.omnivoice.yaml`.

A speaker on the `archive` engine plays registered recordings and needs no voice fields; its turns must contain exactly one `[clip:id]` tag followed by the excerpt transcript.

</details>

## Clips registry

<details><summary>Archival clip integration</summary>

The clips registry (`archive/clips.yaml` by default) records where each archival excerpt comes from:

```yaml
clips:
  interview_excerpt:
    source: archive/sources/interview_excerpt.m4a
    start: 12.40          # seconds into the source
    end: 48.15
    citation: "Author, A. (Year). Title. Publication."
    origin_url: https://example.com/recording
    content_note: Optional editorial note.
```

`source`, `start`, and `end` are required; `citation`, `origin_url`, and `content_note` are optional metadata. The excerpt is decoded with ffmpeg, level-matched to the rendered voices, and given short edge fades.

`scriptcast-clip` cuts an excerpt by naming its first and last words — it transcribes the source with Whisper word timings, copies the source into the project's clip sources directory, writes the registry entry, and prints the script turn to paste:

```bash
scriptcast-clip ~/Downloads/interview.m4a --id interview_excerpt \
    --from "first words of the excerpt" --to "last words of it" \
    --citation "Author, A. (Year). Title." --url https://example.com/recording
```

</details>

## Output files

<details><summary>Files generated by a render</summary>

A render writes an episode directory under `outputs/` (or `--out-dir`):

- `episode_manifest.json` — the per-turn, per-segment timeline: speaker, source timestamp, start/end, speech duration, gaps, checksums. `swift/EpisodeManifest.swift` is the Swift decoding contract for this file, for Swift and iOS apps that read it.
- `render_state.json` — schema 2.0 render state: source hash, turn fingerprints, segment positions. `--detect-changes`, `--precision-insert`, `--regenerate-turns`, and the repair tooling re-read it to preserve unchanged audio and positions across renders.
- `Samples/Processed/<speaker_id>/<turn_id>_chunk_NNNN.wav` — the rendered audio, 48 kHz WAV.
- `<episode>.als` — an Ableton Live set. Beat positions are computed at a fixed 120 BPM, and the generator pins the set's tempo — manual value and tempo automation alike — to 120. The set template comes from `SCRIPTCAST_ALS_TEMPLATE` when set, otherwise the "Podcast & Radio" or default set templates inside `/Applications/Ableton Live*.app`. `--ableton-project-als` copies the generated set into a Live project.
- `<episode>.fcpxml` — a Final Cut Pro timeline, with `--fcpxml`.
- Logic Pro: `--logic` builds the session in a running Logic Pro via AppleScript; `--logic-dry-run` writes `<episode>_logic_export.applescript` instead.
- `<episode>.mp3` — written by `scriptcast-stitch`.
- `TURN_INDEX.csv` — written by `scriptcast-turn-index`.

> [!NOTE]
> Ableton caches each sample's waveform in a sibling `.asd` file. A re-rendered turn keeps its filename while its audio changes, and a stale cache makes Live draw the previous render's waveform. `scriptcast-relayout` deletes every `.asd` under the episode directory so Live re-analyses on open.

</details>

## Contributing

```bash
git clone https://github.com/th30d0re/scriptCast.git
cd scriptCast
pip install -e ".[verify,elevenlabs]"
pip install pytest
python -m pytest tests
```

## Acknowledgements

scriptCast runs on open models and libraries from many projects, and ports HyperFrames' ducking and spectral carve to Rust. The full list is in [ACKNOWLEDGEMENTS.md](ACKNOWLEDGEMENTS.md).

## License

scriptCast is licensed under [GPL-3.0-or-later](LICENSE). Redistributed modifications must carry the same open-source license.
