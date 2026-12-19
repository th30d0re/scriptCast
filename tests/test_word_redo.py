"""Word redo tests use synthetic audio and no speech or ASR models."""
from __future__ import annotations

import hashlib
import json
from pathlib import Path

import numpy
import pytest
import soundfile

from scriptcast.parser import parse_transcript
from scriptcast.tools import word_redo as wr


class FakeEngine:
    sample_rate = 1_000

    def __init__(self):
        self.loads = 0
        self.calls = []

    async def load(self):
        self.loads += 1

    async def synthesize_chunk(self, text, voice, **kwargs):
        self.calls.append((text, voice.speaker_id, kwargs))
        t = numpy.arange(800, dtype=numpy.float32) / self.sample_rate
        return 0.25 * numpy.sin(2 * numpy.pi * 31 * t)


def fake_aligner(_path, _model):
    return [
        {"word": "Alpha", "start": 0.0, "end": 0.2},
        {"word": "subscript", "start": 0.2, "end": 0.6},
        {"word": "omega", "start": 0.6, "end": 0.8},
    ]


@pytest.fixture
def episode(tmp_path: Path):
    script = tmp_path / "script.md"
    script.write_text("Alice (00:00)\nAlpha subscript omega.\n\nAlice (00:01)\nFollowing words.\n")
    turns = parse_transcript(script)
    voices = tmp_path / "voices.yaml"
    voices.write_text(
        "speakers:\n  alice:\n    engine: mlx_kokoro\n    kokoro_voice: af_heart\n    lang_code: a\n"
    )
    speaker = tmp_path / "Samples" / "Processed" / "alice"
    speaker.mkdir(parents=True)
    first_wav = speaker / f"{turns[0].turn_id}_chunk_0000.wav"
    second_wav = speaker / f"{turns[1].turn_id}_chunk_0000.wav"
    t = numpy.arange(1_000, dtype=numpy.float32) / 1_000
    soundfile.write(first_wav, 0.2 * numpy.sin(2 * numpy.pi * 19 * t), 1_000, subtype="PCM_16")
    soundfile.write(second_wav, 0.2 * numpy.sin(2 * numpy.pi * 23 * t[:700]), 1_000,
                    subtype="PCM_16")
    manifest = {
        "schema_version": "1.0.0", "episode_id": "test", "source_file": str(script),
        "model_id": "fake", "sample_rate": 1_000,
        "turns": [
            {"turn_index": 0, "turn_id": turns[0].turn_id, "speaker_id": "alice",
             "start_ms": 0, "end_ms": 1_000, "segments": [{
                 "chunk_index": 0, "segment_wav": first_wav.relative_to(tmp_path).as_posix(),
                 "duration_ms": 1_000, "speech_duration_ms": 1_000, "start_ms": 0,
                 "end_ms": 1_000, "gap_after_ms": 100,
                 "checksum": hashlib.sha256(first_wav.read_bytes()).hexdigest()}]},
            {"turn_index": 1, "turn_id": turns[1].turn_id, "speaker_id": "alice",
             "start_ms": 1_100, "end_ms": 1_800, "segments": [{
                 "chunk_index": 0, "segment_wav": second_wav.relative_to(tmp_path).as_posix(),
                 "duration_ms": 700, "speech_duration_ms": 700, "start_ms": 1_100,
                 "end_ms": 1_800, "gap_after_ms": 0,
                 "checksum": hashlib.sha256(second_wav.read_bytes()).hexdigest()}]},
        ],
    }
    manifest_path = tmp_path / "episode_manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n")
    timings = {
        "manifest_sha256": hashlib.sha256(manifest_path.read_bytes()).hexdigest(), "model": "fake",
        "turns": {
            turns[0].turn_id: [
                {"text": "Alpha", "start_ms": 0, "end_ms": 200},
                {"text": "subscript", "start_ms": 200, "end_ms": 500},
                {"text": "omega.", "start_ms": 500, "end_ms": 800},
            ],
            turns[1].turn_id: [
                {"text": "Following", "start_ms": 0, "end_ms": 300},
                {"text": "words.", "start_ms": 300, "end_ms": 600},
            ],
        },
    }
    (tmp_path / "word_timings.json").write_text(json.dumps(timings, indent=2) + "\n")
    return tmp_path, script, voices, turns, first_wav


def test_index_and_text_resolution():
    timings = [{"text": "One"}, {"text": "subscript,"}, {"text": "three"}]
    assert wr.resolve_words(timings, [2, 1, 1]) == [1, 2]
    assert wr.resolve_words(timings, word_text="SUBSCRIPT") == [1]
    with pytest.raises(ValueError, match="ambiguous"):
        wr.resolve_words(timings + [{"text": "subscript"}], word_text="subscript")
    with pytest.raises(ValueError, match="contiguous"):
        wr.resolve_words(timings, [0, 2])


def test_splice_length_math_and_continuous_boundaries():
    original = numpy.linspace(-0.5, 0.5, 1_000, dtype=numpy.float32)
    replacement = numpy.linspace(0.4, -0.4, 400, dtype=numpy.float32)
    result = wr.splice_word(original, replacement, 200, 500, 1_000)
    assert len(result) == 1_100
    # Equal-power edge blends retain the old word's edge samples, preventing a boundary step.
    assert result[200] == pytest.approx(original[200])
    assert result[599] == pytest.approx(original[499], abs=1e-7)
    assert abs(result[200] - result[199]) < 0.002
    assert abs(result[600] - result[599]) < 0.002


def test_apply_shifts_manifest_timings_backup_and_is_idempotent(episode):
    directory, script, voices, turns, wav = episode
    engine = FakeEngine()
    result = wr.redo_words(directory, script, voices, 0, word_text="subscript", take=1,
                           engine=engine, aligner=fake_aligner)
    assert result["applied"] and result["words"] == [1]
    assert engine.loads == 1 and len(engine.calls) == 1
    manifest = json.loads((directory / "episode_manifest.json").read_text())
    first, following = manifest["turns"]
    segment = first["segments"][0]
    assert segment["duration_ms"] == segment["speech_duration_ms"] == 1_100
    assert first["end_ms"] == 1_100
    assert following["start_ms"] == 1_200 and following["end_ms"] == 1_900
    assert following["segments"][0]["start_ms"] == 1_200
    assert segment["checksum"] == hashlib.sha256(wav.read_bytes()).hexdigest()
    backup = wav.with_name(f"{wav.stem}.before-wordredo.wav")
    assert backup.exists() and soundfile.info(backup).frames == 1_000
    timings = json.loads((directory / "word_timings.json").read_text())
    assert timings["manifest_sha256"] == hashlib.sha256(
        (directory / "episode_manifest.json").read_bytes()).hexdigest()
    words = timings["turns"][turns[0].turn_id]
    assert words[1] == {"text": "subscript", "start_ms": 200, "end_ms": 600}
    assert words[2] == {"text": "omega.", "start_ms": 600, "end_ms": 900}

    stable = {path: path.read_bytes() for path in (wav, backup, directory / "episode_manifest.json",
                                                   directory / "word_timings.json")}
    second = wr.redo_words(directory, script, voices, 0, words=[1], take=1,
                           engine=FakeEngine(), aligner=fake_aligner)
    assert second["applied"]
    assert all(path.read_bytes() == raw for path, raw in stable.items())


def test_candidates_only_and_dry_run(episode):
    directory, script, voices, _, wav = episode
    before = {path.relative_to(directory): path.read_bytes() for path in directory.rglob("*") if path.is_file()}
    dry = wr.redo_words(directory, script, voices, 0, words=[1], dry_run=True,
                        engine=FakeEngine(), aligner=fake_aligner)
    assert not dry["applied"]
    assert before == {path.relative_to(directory): path.read_bytes()
                      for path in directory.rglob("*") if path.is_file()}

    candidates = wr.redo_words(directory, script, voices, 0, words=[1], candidate_count=2,
                               engine=FakeEngine(), aligner=fake_aligner)
    assert not candidates["applied"] and all(Path(path).is_file() for path in candidates["candidates"])
    assert soundfile.info(wav).frames == 1_000
    report = next((wav.parent / "wordredo").glob("*_report.txt"))
    assert "400 ms vs original 300 ms" in report.read_text()

    stretch_calls = []

    def fake_stretch(audio, rate, pace):
        stretch_calls.append((len(audio), rate, pace))
        return numpy.pad(audio, (0, 100))

    paced = wr.redo_words(directory, script, voices, 0, words=[1], pace=0.8,
                          engine=FakeEngine(), aligner=fake_aligner, stretch_fn=fake_stretch)
    assert stretch_calls == [(400, 1_000, 0.8)]
    assert soundfile.info(paced["candidates"][0]).frames == 500


def test_refuses_stale_word_timings_without_writes(episode):
    directory, script, voices, _, _ = episode
    timings = directory / "word_timings.json"
    data = json.loads(timings.read_text())
    data["manifest_sha256"] = "stale"
    timings.write_text(json.dumps(data))
    before = {path.relative_to(directory): path.read_bytes() for path in directory.rglob("*") if path.is_file()}
    with pytest.raises(ValueError, match="does not match"):
        wr.redo_words(directory, script, voices, 0, words=[1], take=1,
                      engine=FakeEngine(), aligner=fake_aligner)
    assert before == {path.relative_to(directory): path.read_bytes()
                      for path in directory.rglob("*") if path.is_file()}


def test_cli_json_is_one_line_and_pace_validation(episode, capsys):
    directory, script, voices, _, _ = episode
    assert wr.main([
        str(directory), "--script", str(script), "--voices", str(voices),
        "--turn", "0", "--word-text", "subscript", "--dry-run", "--json",
    ]) == 0
    output = capsys.readouterr()
    lines = output.out.splitlines()
    assert len(lines) == 1
    assert json.loads(lines[0]) == {
        "turn": 0, "words": [1],
        "candidates": [str(directory / "Samples" / "Processed" / "alice" / "wordredo" /
                           f"{parse_transcript(script)[0].turn_id}_words_1_pace_1.000_take_001.wav")],
        "applied": False,
    }
    with pytest.raises(ValueError, match="pace"):
        wr.redo_words(directory, script, voices, 0, words=[1], pace=1.21, dry_run=True)


def test_apply_moves_render_state_with_the_manifest(episode):
    directory, script, voices, turns, _wav = episode
    state_path = directory / "render_state.json"
    state_path.write_text(json.dumps({"schema_version": "2.0", "segments": [
        {"turn_id": turns[0].turn_id, "chunk_index": 0, "start_ms": 0,
         "duration_ms": 1_000, "speech_duration_ms": 1_000, "gap_after_ms": 100},
        {"turn_id": turns[1].turn_id, "chunk_index": 0, "start_ms": 1_100,
         "duration_ms": 700, "speech_duration_ms": 700, "gap_after_ms": 0},
    ]}))
    wr.redo_words(directory, script, voices, 0, word_text="subscript", take=1,
                  engine=FakeEngine(), aligner=fake_aligner)
    manifest = json.loads((directory / "episode_manifest.json").read_text())
    published = {(t["turn_id"], s["chunk_index"]): s for t in manifest["turns"] for s in t["segments"]}
    state = json.loads(state_path.read_text())
    for entry in state["segments"]:
        segment = published[(entry["turn_id"], entry["chunk_index"])]
        assert entry["start_ms"] == segment["start_ms"]
        assert entry["duration_ms"] == segment["duration_ms"]
        assert entry["speech_duration_ms"] == segment["speech_duration_ms"]
    assert state["segments"][0]["duration_ms"] == 1_100
    assert state["segments"][1]["start_ms"] == 1_200
    assert state["segments"][0]["gap_after_ms"] == 100
