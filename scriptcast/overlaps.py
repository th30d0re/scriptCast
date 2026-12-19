"""Resolve overlapping speech after incremental renders.

Regenerating a turn keeps every segment at its previous start so that pictures and
DAW edits stay where they are. A regenerated take that runs longer than its slot then
plays over the start of the next turn. `resolve_overlaps` pushes the following segments
later by exactly the missing amount. The push carries forward only while the segments
lack slack: the first segment whose old position leaves enough silence before it takes
its original position back, so the shift stays local and never accumulates.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
import tempfile
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from pathlib import Path

SegmentKey = tuple[str, int]


@dataclass(frozen=True)
class Span:
    key: SegmentKey
    order: tuple[int, int]
    speech_ms: int
    gap_after_ms: int


def resolve_overlaps(
    spans: Iterable[Span],
    positions: Mapping[SegmentKey, int],
) -> tuple[dict[SegmentKey, int], dict[SegmentKey, int]]:
    """Return (new positions, shift in ms per moved segment).

    Segments without a stored position are left to the caller's cursor logic and end any
    carried shift, because their start is not known here.
    """
    ordered = sorted(spans, key=lambda span: span.order)
    resolved = dict(positions)
    shifts: dict[SegmentKey, int] = {}
    carry = 0
    for index, span in enumerate(ordered):
        start = positions.get(span.key)
        if start is None:
            carry = 0
            continue
        if carry:
            resolved[span.key] = start + carry
            shifts[span.key] = carry
        if index + 1 >= len(ordered):
            break
        following = positions.get(ordered[index + 1].key)
        if following is None:
            carry = 0
            continue
        needed = start + carry + span.speech_ms + span.gap_after_ms - following
        carry = max(0, needed)
    return resolved, shifts


def spans_from_results(segments: Iterable[object]) -> list[Span]:
    """Build spans from `SegmentResult` objects."""
    return [
        Span(
            key=(segment.turn_id, segment.chunk_index),
            order=(segment.turn_index, segment.chunk_index),
            speech_ms=segment.speech_duration_ms,
            gap_after_ms=segment.gap_after_ms,
        )
        for segment in segments
    ]


def summarize(shifts: Mapping[SegmentKey, int], turn_index_by_id: Mapping[str, int]) -> list[dict[str, int]]:
    """Group shifted turns into contiguous runs for a short report."""
    by_turn: dict[int, int] = {}
    for (turn_id, _chunk), shift in shifts.items():
        index = turn_index_by_id.get(turn_id)
        if index is not None:
            by_turn[index] = max(by_turn.get(index, 0), shift)
    runs: list[dict[str, int]] = []
    for index in sorted(by_turn):
        if runs and index == runs[-1]["last_turn"] + 1:
            runs[-1]["last_turn"] = index
            runs[-1]["max_shift_ms"] = max(runs[-1]["max_shift_ms"], by_turn[index])
        else:
            runs.append({"first_turn": index, "last_turn": index, "max_shift_ms": by_turn[index]})
    return runs


def _atomic_bytes(path: Path, raw: bytes) -> None:
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, prefix=f".{path.name}.", suffix=".tmp", delete=False) as handle:
            temporary = Path(handle.name)
            handle.write(raw)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def _word_shifts(manifest: dict, resolved: Mapping[SegmentKey, int]) -> dict[str, list[tuple[int, int]]]:
    """Per turn id: (old offset of a chunk from the turn start, change of that offset), by offset."""
    shifts: dict[str, list[tuple[int, int]]] = {}
    for turn in manifest["turns"]:
        segments = turn["segments"]
        if not segments:
            continue
        key = turn["turn_id"]
        old_turn_start = turn["start_ms"]
        new_turn_start = resolved[(key, segments[0]["chunk_index"])]
        rows = []
        for segment in segments:
            old = segment["start_ms"] - old_turn_start
            new = resolved[(key, segment["chunk_index"])] - new_turn_start
            rows.append((old, new - old))
        rows.sort()
        if any(delta for _, delta in rows):
            shifts[key] = rows
    return shifts


def _shift_words(turns: dict, shifts: Mapping[str, list[tuple[int, int]]]) -> None:
    for turn_id, rows in shifts.items():
        for word in turns.get(turn_id, []):
            delta = 0
            for offset, change in rows:
                if word["start_ms"] >= offset:
                    delta = change
            if delta:
                word["start_ms"] += delta
                word["end_ms"] += delta


def fix_episode(episode_dir: Path, *, dry_run: bool = False) -> dict[str, object]:
    """Rewrite an episode's manifest, render state and word-timings digest without overlaps."""
    manifest_path = episode_dir / "episode_manifest.json"
    state_path = episode_dir / "render_state.json"
    timings_path = episode_dir / "word_timings.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

    spans: list[Span] = []
    positions: dict[SegmentKey, int] = {}
    turn_index_by_id: dict[str, int] = {}
    for turn in manifest["turns"]:
        turn_index_by_id[turn["turn_id"]] = turn["turn_index"]
        for segment in turn["segments"]:
            key = (turn["turn_id"], segment["chunk_index"])
            positions[key] = segment["start_ms"]
            spans.append(Span(key, (turn["turn_index"], segment["chunk_index"]),
                              segment["speech_duration_ms"], segment["gap_after_ms"]))
    resolved, shifts = resolve_overlaps(spans, positions)
    runs = summarize(shifts, turn_index_by_id)
    result: dict[str, object] = {"shifted_segments": len(shifts), "runs": runs, "applied": False}
    if not shifts or dry_run:
        return result

    backup = episode_dir / "episode_manifest.before-overlaps.json"
    if not backup.exists():
        backup.write_bytes(manifest_path.read_bytes())

    # Word timings are offsets from the turn start. A later chunk that moves by a different
    # amount than the first one carries its words with it.
    word_shifts = _word_shifts(manifest, resolved)

    for turn in manifest["turns"]:
        for segment in turn["segments"]:
            start = resolved[(turn["turn_id"], segment["chunk_index"])]
            segment["start_ms"] = start
            segment["end_ms"] = start + segment["speech_duration_ms"]
        if turn["segments"]:
            turn["start_ms"] = turn["segments"][0]["start_ms"]
            turn["end_ms"] = turn["segments"][-1]["end_ms"]
    manifest_raw = (json.dumps(manifest, indent=2, ensure_ascii=False) + "\n").encode("utf-8")

    if state_path.exists():
        state = json.loads(state_path.read_text(encoding="utf-8"))
        for segment in state.get("segments", []):
            key = (segment["turn_id"], segment["chunk_index"])
            if key in resolved:
                segment["start_ms"] = resolved[key]
        _atomic_bytes(state_path, (json.dumps(state, indent=2) + "\n").encode("utf-8"))
    _atomic_bytes(manifest_path, manifest_raw)
    if timings_path.exists():
        timings = json.loads(timings_path.read_text(encoding="utf-8"))
        _shift_words(timings.get("turns", {}), word_shifts)
        timings["manifest_sha256"] = hashlib.sha256(manifest_raw).hexdigest()
        _atomic_bytes(timings_path, (json.dumps(timings, indent=2, ensure_ascii=False) + "\n").encode("utf-8"))
    result["applied"] = True
    return result


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Push overlapping segments later until each turn ends before the next begins.")
    parser.add_argument("episode_dir", type=Path)
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    result = fix_episode(args.episode_dir, dry_run=args.dry_run)
    if args.json:
        print(json.dumps(result))
    else:
        for run in result["runs"]:  # type: ignore[union-attr]
            print(f"turns {run['first_turn']}-{run['last_turn']} moved up to {run['max_shift_ms']} ms later")
        print("applied" if result["applied"] else ("dry run" if args.dry_run else "no overlaps"))
    return 0


if __name__ == "__main__":
    sys.exit(main())
