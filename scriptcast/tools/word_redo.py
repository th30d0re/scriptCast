"""Re-record selected words in one rendered turn and splice in a chosen take."""
from __future__ import annotations

import argparse
import asyncio
import contextlib
import hashlib
import json
import math
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Callable

import numpy
import soundfile
from scipy.signal import resample_poly

from scriptcast.__main__ import (
    _engine_for_key,
    _speech_jobs,
    _turn_is_emphasised,
)
from scriptcast.long_speech import speak
from scriptcast.markup import tokenize_markup
from scriptcast.parser import parse_transcript
from scriptcast.tools.captions import _assign_times, _fill_gaps, normalize
from scriptcast.tools.word_timings import DEFAULT_MODEL, atomic_write, transcribe
from scriptcast.voices import load_voices

_CROSSFADE_MS = 12
_NEIGHBOUR_MS = 150


def _manifest_digest(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def resolve_words(
    timings: list[dict],
    indexes: list[int] | None = None,
    word_text: str | None = None,
) -> list[int]:
    """Resolve and validate a contiguous word selection."""
    if (indexes is None) == (word_text is None):
        raise ValueError("Pass exactly one of words or word_text")
    if word_text is not None:
        wanted = normalize(word_text)
        matches = [i for i, word in enumerate(timings) if normalize(str(word["text"])) == wanted]
        if not matches:
            raise ValueError(f"Word {word_text!r} is absent from this turn")
        if len(matches) != 1:
            raise ValueError(f"Word {word_text!r} is ambiguous in this turn")
        return matches
    assert indexes is not None
    selected = sorted(set(indexes))
    if not selected or selected[0] < 0 or selected[-1] >= len(timings):
        raise ValueError(f"Word indexes must be between 0 and {len(timings) - 1}")
    if selected != list(range(selected[0], selected[-1] + 1)):
        raise ValueError("Word indexes must form one contiguous range")
    return selected


def _parse_word_indexes(value: str) -> list[int]:
    try:
        indexes = [int(part.strip()) for part in value.split(",") if part.strip()]
    except ValueError as exc:
        raise argparse.ArgumentTypeError("Expected comma-separated 0-based word indexes") from exc
    if not indexes or min(indexes) < 0:
        raise argparse.ArgumentTypeError("Word indexes must be nonnegative")
    return indexes


def _aligned_context_span(
    heard: list[dict], context_words: list[str], target_lo: int, target_hi: int,
    duration_s: float,
) -> tuple[float, float, list[tuple[float, float]]]:
    words = [
        {"turn": 0, "position": i, "text": text, "norm": normalize(text), "clip": False}
        for i, text in enumerate(context_words)
    ]
    _assign_times(words, heard)
    _fill_gaps(words, {0: (0.0, duration_s)})
    spans = [(float(word["start"]), float(word["end"])) for word in words]
    start, end = spans[target_lo][0], spans[target_hi][1]
    if not math.isfinite(start) or not math.isfinite(end) or not 0 <= start < end <= duration_s:
        raise ValueError("Aligner returned an invalid target-word span")
    return start, end, spans


def _resample(audio: numpy.ndarray, source_rate: int, target_rate: int) -> numpy.ndarray:
    if source_rate == target_rate:
        return numpy.asarray(audio, dtype=numpy.float32)
    divisor = math.gcd(source_rate, target_rate)
    return resample_poly(audio, target_rate // divisor, source_rate // divisor).astype(numpy.float32)


def _pace_with_ffmpeg(audio: numpy.ndarray, sample_rate: int, pace: float) -> numpy.ndarray:
    if pace == 1.0:
        return audio
    ffmpeg = shutil.which("ffmpeg")
    if ffmpeg is None:
        raise RuntimeError("--pace requires ffmpeg on PATH")
    completed = subprocess.run(
        [
            ffmpeg, "-v", "error", "-f", "f32le", "-ac", "1", "-ar", str(sample_rate),
            "-i", "-", "-af", f"atempo={pace:.6f}", "-f", "f32le", "-ac", "1",
            "-ar", str(sample_rate), "-",
        ],
        input=numpy.asarray(audio, dtype="<f4").tobytes(), capture_output=True, check=False,
    )
    if completed.returncode:
        raise RuntimeError(completed.stderr.decode(errors="replace").strip() or "ffmpeg atempo failed")
    result = numpy.frombuffer(completed.stdout, dtype="<f4").copy()
    if result.size == 0:
        raise RuntimeError("ffmpeg atempo produced empty audio")
    return result


def _match_loudness(
    replacement: numpy.ndarray, original: numpy.ndarray, start: int, end: int,
    sample_rate: int,
) -> numpy.ndarray:
    neighbour = max(1, round(sample_rate * _NEIGHBOUR_MS / 1000))
    reference = numpy.concatenate((original[max(0, start - neighbour):start],
                                   original[end:min(len(original), end + neighbour)]))
    reference_rms = float(numpy.sqrt(numpy.mean(reference ** 2))) if reference.size else 0.0
    replacement_rms = float(numpy.sqrt(numpy.mean(replacement ** 2))) if replacement.size else 0.0
    if reference_rms > 0 and replacement_rms > 0:
        replacement = replacement * (reference_rms / replacement_rms)
    peak = float(numpy.max(numpy.abs(replacement))) if replacement.size else 0.0
    if peak > 0.999:
        replacement = replacement * (0.999 / peak)
    return replacement.astype(numpy.float32)


def splice_word(
    original: numpy.ndarray, replacement: numpy.ndarray, start: int, end: int,
    sample_rate: int, fade_ms: int = _CROSSFADE_MS,
) -> numpy.ndarray:
    """Replace ``[start:end]`` with exact length math and equal-power edge blends."""
    if not 0 <= start < end <= len(original) or replacement.size == 0:
        raise ValueError("Invalid splice bounds or empty replacement")
    old = original[start:end]
    blended = numpy.asarray(replacement, dtype=numpy.float32).copy()
    fade = min(round(sample_rate * fade_ms / 1000), len(old), len(blended) // 2)
    if fade > 0:
        theta = numpy.linspace(0.0, numpy.pi / 2, fade, endpoint=True, dtype=numpy.float32)
        fade_out, fade_in = numpy.cos(theta), numpy.sin(theta)
        blended[:fade] = old[:fade] * fade_out + blended[:fade] * fade_in
        blended[-fade:] = blended[-fade:] * fade_out + old[-fade:] * fade_in
    return numpy.concatenate((original[:start], blended, original[end:])).astype(numpy.float32)


def _candidate_stem(turn_id: str, selected: list[int], pace: float) -> str:
    words = "-".join(str(index) for index in selected)
    return f"{turn_id}_words_{words}_pace_{pace:.3f}"


def _atomic_wav(path: Path, audio: numpy.ndarray, sample_rate: int) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.parent / f".{path.name}.{os.getpid()}.tmp.wav"
    try:
        soundfile.write(temporary, audio, sample_rate, subtype="PCM_16")
        os.replace(temporary, path)
    finally:
        temporary.unlink(missing_ok=True)


def _json_bytes(data: dict) -> bytes:
    return (json.dumps(data, ensure_ascii=False, indent=2, allow_nan=False) + "\n").encode()


def _atomic_bytes(path: Path, raw: bytes) -> None:
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, prefix=f".{path.name}.",
                                         suffix=".tmp", delete=False) as handle:
            temporary = Path(handle.name)
            handle.write(raw)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def _shift_manifest(manifest: dict, turn: dict, segment: dict, duration_ms: int,
                    speech_duration_ms: int, checksum: str, marker: dict) -> int:
    old_speech = int(segment["speech_duration_ms"])
    delta = speech_duration_ms - old_speech
    segment.update(duration_ms=duration_ms, speech_duration_ms=speech_duration_ms,
                   end_ms=int(segment["start_ms"]) + speech_duration_ms,
                   checksum=checksum, word_redo=marker)
    passed = False
    for current_turn in sorted(manifest["turns"], key=lambda item: item["turn_index"]):
        if current_turn is turn:
            after = False
            for current_segment in sorted(current_turn["segments"], key=lambda item: item["chunk_index"]):
                if current_segment is segment:
                    after = True
                    continue
                if after:
                    current_segment["start_ms"] += delta
                    current_segment["end_ms"] += delta
            if current_turn["segments"]:
                current_turn["start_ms"] = min(s["start_ms"] for s in current_turn["segments"])
                current_turn["end_ms"] = max(s["end_ms"] for s in current_turn["segments"])
            passed = True
        elif passed:
            current_turn["start_ms"] += delta
            current_turn["end_ms"] += delta
            for current_segment in current_turn["segments"]:
                current_segment["start_ms"] += delta
                current_segment["end_ms"] += delta
    return delta


def _sync_render_state(state_path: Path, manifest: dict) -> None:
    """Copy segment positions and durations from the edited manifest into render_state.json.

    Resume and selective regeneration read their position map from the render
    state, so it must move with the manifest.
    """
    if not state_path.exists():
        return
    state = json.loads(state_path.read_text(encoding="utf-8"))
    published = {(turn["turn_id"], segment["chunk_index"]): segment
                 for turn in manifest["turns"] for segment in turn["segments"]}
    for entry in state.get("segments", []):
        segment = published.get((entry["turn_id"], entry["chunk_index"]))
        if segment is None:
            continue
        for key in ("start_ms", "duration_ms", "speech_duration_ms"):
            if key in segment and key in entry:
                entry[key] = segment[key]
    _atomic_bytes(state_path, (json.dumps(state, indent=2) + "\n").encode("utf-8"))


def _shift_timings(words: list[dict], selected: list[int], replacement_spans_ms: list[tuple[int, int]],
                   replacement_ms: int) -> int:
    original_start = int(words[selected[0]]["start_ms"])
    original_end = int(words[selected[-1]]["end_ms"])
    old_ms = original_end - original_start
    scale = replacement_ms / max(1, replacement_spans_ms[-1][1] - replacement_spans_ms[0][0])
    base = replacement_spans_ms[0][0]
    for index, span in zip(selected, replacement_spans_ms):
        words[index]["start_ms"] = original_start + round((span[0] - base) * scale)
        words[index]["end_ms"] = original_start + round((span[1] - base) * scale)
    words[selected[-1]]["end_ms"] = original_start + replacement_ms
    delta = replacement_ms - old_ms
    for word in words[selected[-1] + 1:]:
        word["start_ms"] += delta
        word["end_ms"] += delta
    return delta


async def _make_candidates(
    count: int, paths: list[Path], phrase: str, context_words: list[str], context_target: tuple[int, int],
    engine, voice, aligner, model: str, pace: float, target_rate: int, expressive: bool,
    instruct: str | None, stretch_fn,
) -> tuple[list[numpy.ndarray], list[list[tuple[int, int]]]]:
    await engine.load()
    results, spans_results = [], []
    try:
        for index in range(count):
            raw = numpy.asarray(await speak(engine, voice, phrase, expressive=expressive,
                                            instruct=instruct), dtype=numpy.float32).reshape(-1)
            if raw.size == 0:
                raise ValueError("Synthesis produced empty audio")
            with tempfile.TemporaryDirectory(prefix="scriptcast-wordredo-") as directory:
                context_path = Path(directory) / "context.wav"
                soundfile.write(context_path, raw, int(engine.sample_rate), subtype="PCM_16")
                heard = aligner(context_path, model)
            start_s, end_s, spans = _aligned_context_span(
                heard, context_words, context_target[0], context_target[1], raw.size / engine.sample_rate,
            )
            lo, hi = round(start_s * engine.sample_rate), round(end_s * engine.sample_rate)
            cut = raw[max(0, lo):min(raw.size, hi)]
            if cut.size == 0:
                raise ValueError("Aligned target word has no audio")
            cut = _resample(cut, int(engine.sample_rate), target_rate)
            cut = stretch_fn(cut, target_rate, pace)
            target_start = spans[context_target[0]][0]
            span_ms = [
                (round((spans[i][0] - target_start) * 1000 / pace),
                 round((spans[i][1] - target_start) * 1000 / pace))
                for i in range(context_target[0], context_target[1] + 1)
            ]
            _atomic_wav(paths[index], cut, target_rate)
            stored, stored_rate = soundfile.read(paths[index], dtype="float32")
            if stored_rate != target_rate:  # pragma: no cover - soundfile invariant
                raise ValueError(f"Candidate sample rate changed while writing: {paths[index]}")
            results.append(numpy.asarray(stored, dtype=numpy.float32))
            spans_results.append(span_ms)
    finally:
        close = getattr(engine, "close", None)
        if callable(close):
            close()
    return results, spans_results


def redo_words(
    episode_dir: Path | str,
    script: Path | str,
    voices: Path | str,
    turn: int,
    words: list[int] | None = None,
    *,
    word_text: str | None = None,
    take: int | None = None,
    candidate_count: int = 1,
    pace: float = 1.0,
    dry_run: bool = False,
    engine=None,
    engine_factory: Callable | None = None,
    aligner: Callable | None = None,
    stretch_fn: Callable | None = None,
) -> dict:
    """Create audition takes and optionally apply one to a rendered word span."""
    episode_dir, script, voices = Path(episode_dir).resolve(), Path(script).resolve(), Path(voices).resolve()
    if not 0.8 <= pace <= 1.2 or not math.isfinite(pace):
        raise ValueError("pace must be between 0.8 and 1.2")
    if candidate_count < 1 or take is not None and take < 1:
        raise ValueError("candidate and take numbers start at 1")
    manifest_path, timings_path = episode_dir / "episode_manifest.json", episode_dir / "word_timings.json"
    manifest_raw, timings_raw = manifest_path.read_bytes(), timings_path.read_bytes()
    manifest, timing_data = json.loads(manifest_raw), json.loads(timings_raw)
    if timing_data.get("manifest_sha256") != _manifest_digest(manifest_raw):
        raise ValueError("word_timings.json does not match episode_manifest.json; rerun scriptcast-word-timings")
    matches = [entry for entry in manifest["turns"] if int(entry["turn_index"]) == turn]
    if len(matches) != 1:
        raise ValueError(f"Turn {turn} is absent from the manifest")
    manifest_turn = matches[0]
    parsed = tokenize_markup(parse_transcript(script))
    script_matches = [entry for entry in parsed if entry.turn_index == turn]
    if len(script_matches) != 1 or script_matches[0].turn_id != manifest_turn["turn_id"]:
        raise ValueError(f"Turn {turn} no longer matches the script; re-render first")
    script_turn = script_matches[0]
    turn_words = timing_data.get("turns", {}).get(manifest_turn["turn_id"])
    if not isinstance(turn_words, list) or not turn_words:
        raise ValueError(f"Turn {turn} has no word timings")
    selected = resolve_words(turn_words, words, word_text)
    original_start, original_end = int(turn_words[selected[0]]["start_ms"]), int(turn_words[selected[-1]]["end_ms"])
    containing = []
    for segment in manifest_turn["segments"]:
        relative_start = int(segment["start_ms"]) - int(manifest_turn["start_ms"])
        relative_end = relative_start + int(segment["duration_ms"])
        if relative_start <= original_start and original_end <= relative_end:
            containing.append((segment, relative_start))
    if len(containing) != 1:
        raise ValueError("Selected words must fall inside one rendered segment")
    segment, segment_offset = containing[0]
    wav_path = (episode_dir / segment["segment_wav"]).resolve()
    if not wav_path.is_relative_to(episode_dir) or not wav_path.is_file():
        raise ValueError(f"Missing or unsafe segment WAV: {segment['segment_wav']}")
    info = soundfile.info(wav_path)
    if info.channels != 1:
        raise ValueError("Word redo currently requires a mono rendered segment")
    stem = _candidate_stem(manifest_turn["turn_id"], selected, pace)
    candidate_dir = wav_path.parent / "wordredo"
    generate_count = max(candidate_count, take or 0)
    candidate_paths = [candidate_dir / f"{stem}_take_{i:03d}.wav" for i in range(1, generate_count + 1)]
    metadata_path = candidate_dir / f"{stem}_candidates.json"
    result = {"turn": turn, "words": selected,
              "candidates": [str(path) for path in candidate_paths], "applied": False}
    if dry_run:
        return result

    existing = [path.exists() for path in candidate_paths]
    candidate_audio: list[numpy.ndarray] = []
    candidate_spans: list[list[tuple[int, int]]] = []
    needs_generation = not all(existing)
    context_lo, context_hi = max(0, selected[0] - 3), min(len(turn_words) - 1, selected[-1] + 3)
    context = [str(word["text"]) for word in turn_words[context_lo:context_hi + 1]]
    target_in_context = (selected[0] - context_lo, selected[-1] - context_lo)
    if needs_generation:
        configs = load_voices(voices)
        if manifest_turn["speaker_id"] not in configs:
            raise ValueError(f"No voice configured for speaker {manifest_turn['speaker_id']}")
        voice = configs[manifest_turn["speaker_id"]]
        if voice.engine == "archive":
            raise ValueError("Archive turns cannot be re-synthesized word by word")
        if engine is None:
            factory = engine_factory or _engine_for_key
            engine = factory(voice.engine, str(manifest.get("model_id", "")) or "prince-canuma/Kokoro-82M",
                             trim_edges=True)
        jobs = _speech_jobs(script_turn, 0, voice)
        job = next((item for item in jobs if item.chunk_index == int(segment["chunk_index"])), None)
        candidate_audio, candidate_spans = asyncio.run(_make_candidates(
            generate_count, candidate_paths, " ".join(context), context, target_in_context,
            engine, voice, aligner or transcribe, str(timing_data.get("model", DEFAULT_MODEL)), pace,
            int(info.samplerate), _turn_is_emphasised(script_turn), job.instruct if job else None,
            stretch_fn or _pace_with_ffmpeg,
        ))
        atomic_write(metadata_path, {
            "turn_id": manifest_turn["turn_id"], "words": selected, "pace": pace,
            "takes": [{"path": path.name, "word_spans_ms": spans}
                      for path, spans in zip(candidate_paths, candidate_spans)],
        })
    else:
        metadata = json.loads(metadata_path.read_text()) if metadata_path.exists() else {}
        stored = metadata.get("takes", [])
        for path in candidate_paths:
            audio, rate = soundfile.read(path, dtype="float32")
            if rate != info.samplerate:
                raise ValueError(f"Candidate sample rate changed: {path}")
            candidate_audio.append(numpy.asarray(audio, dtype=numpy.float32))
            entry = next((item for item in stored if item.get("path") == path.name), None)
            if entry is not None and len(entry.get("word_spans_ms", [])) == len(selected):
                candidate_spans.append([tuple(map(int, span)) for span in entry["word_spans_ms"]])
            else:
                # Compatibility for candidates made before the metadata sidecar existed.
                width = round(len(audio) / rate * 1000)
                count = len(selected)
                candidate_spans.append([(round(i * width / count), round((i + 1) * width / count))
                                        for i in range(count)])

    chosen_path = candidate_paths[take - 1] if take is not None else None
    marker = ({"words": selected,
               "candidate_checksum": hashlib.sha256(chosen_path.read_bytes()).hexdigest(),
               "pace": pace} if chosen_path is not None else None)
    if marker is not None and segment.get("word_redo") == marker:
        result["applied"] = True
        return result

    original_ms = original_end - original_start
    report = candidate_dir / f"{stem}_report.txt"
    lines = [f"take {i}: {round(len(audio) / info.samplerate * 1000)} ms vs original {original_ms} ms"
             for i, audio in enumerate(candidate_audio, start=1)]
    report.write_text("\n".join(lines) + "\n", encoding="utf-8")
    if take is None:
        return result

    assert chosen_path is not None and marker is not None
    replacement = candidate_audio[take - 1]
    original, rate = soundfile.read(wav_path, dtype="float32")
    original = numpy.asarray(original, dtype=numpy.float32)
    start = round((original_start - segment_offset) * rate / 1000)
    end = round((original_end - segment_offset) * rate / 1000)
    replacement = _match_loudness(replacement, original, start, end, rate)
    edited = splice_word(original, replacement, start, end, rate)
    replacement_ms = round(len(replacement) / rate * 1000)
    timing_delta = _shift_timings(turn_words, selected, candidate_spans[take - 1], replacement_ms)
    # Internal word replacement and the rendered timeline should move by the same sample delta.
    sample_delta = round((len(replacement) - (end - start)) / rate * 1000)
    if abs(timing_delta - sample_delta) > 1:
        raise ValueError("Word timing and audio splice deltas disagree")
    if manifest_path.read_bytes() != manifest_raw or timings_path.read_bytes() != timings_raw:
        raise ValueError("Manifest or word timings changed during word redo; retry")
    backup = wav_path.with_name(f"{wav_path.stem}.before-wordredo{wav_path.suffix}")
    if not backup.exists():
        shutil.copy2(wav_path, backup)
    _atomic_wav(wav_path, edited, rate)
    new_checksum = hashlib.sha256(wav_path.read_bytes()).hexdigest()
    duration_ms = int(len(edited) / rate * 1000)
    # The edit is internal to the spoken span, so the established speech tail
    # moves by the exact splice delta (re-running the threshold detector could
    # choose a different tail for reasons unrelated to this word).
    speech_ms = max(0, min(duration_ms, int(segment["speech_duration_ms"]) + sample_delta))
    _shift_manifest(manifest, manifest_turn, segment, duration_ms, speech_ms, new_checksum, marker)
    new_manifest_raw = _json_bytes(manifest)
    timing_data["manifest_sha256"] = _manifest_digest(new_manifest_raw)
    _sync_render_state(episode_dir / "render_state.json", manifest)
    _atomic_bytes(manifest_path, new_manifest_raw)
    atomic_write(timings_path, timing_data)
    result["applied"] = True
    return result


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("episode_dir", type=Path)
    parser.add_argument("--script", type=Path, required=True)
    parser.add_argument("--voices", type=Path, required=True)
    parser.add_argument("--turn", type=int, required=True)
    selection = parser.add_mutually_exclusive_group(required=True)
    selection.add_argument("--words", type=_parse_word_indexes)
    selection.add_argument("--word-text")
    parser.add_argument("--take", type=int, help="Apply this 1-based candidate take")
    parser.add_argument("--candidates", type=int, default=1, help="Number of audition takes to create")
    parser.add_argument("--pace", type=float, default=1.0)
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    try:
        # Engines sometimes print model-loading progress. Keep stdout a strict
        # one-record interface for callers using --json.
        with contextlib.redirect_stdout(sys.stderr) if args.json else contextlib.nullcontext():
            result = redo_words(
                args.episode_dir, args.script, args.voices, args.turn, args.words,
                word_text=args.word_text, take=args.take, candidate_count=args.candidates,
                pace=args.pace, dry_run=args.dry_run,
            )
        if args.json:
            print(json.dumps(result, separators=(",", ":")))
        else:
            for candidate in result["candidates"]:
                print(candidate)
            print("applied" if result["applied"] else "candidates ready; pass --take K to apply")
        return 0
    except (OSError, ValueError, RuntimeError, KeyError, TypeError, json.JSONDecodeError) as exc:
        print(f"scriptcast-word-redo: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
