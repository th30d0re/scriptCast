import hashlib
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase

from scriptcast.overlaps import Span, fix_episode, resolve_overlaps, summarize


def span(turn: str, order: int, speech: int, gap: int = 350, chunk: int = 0) -> Span:
    return Span((turn, chunk), (order, chunk), speech, gap)


class ResolveOverlapsTests(TestCase):
    def test_no_overlap_changes_nothing(self) -> None:
        spans = [span("a", 0, 1000), span("b", 1, 1000)]
        positions = {("a", 0): 0, ("b", 0): 1350}
        resolved, shifts = resolve_overlaps(spans, positions)
        self.assertEqual(resolved, positions)
        self.assertEqual(shifts, {})

    def test_longer_take_pushes_followers_until_slack_absorbs_it(self) -> None:
        # a overruns its slot by 500 ms; b has 200 ms of spare silence; c is back in place.
        spans = [span("a", 0, 1500), span("b", 1, 1000), span("c", 2, 1000)]
        positions = {("a", 0): 0, ("b", 0): 1350, ("c", 0): 2700 + 200}
        resolved, shifts = resolve_overlaps(spans, positions)
        self.assertEqual(resolved[("a", 0)], 0)
        self.assertEqual(resolved[("b", 0)], 1350 + 500)
        self.assertEqual(resolved[("c", 0)], 2900 + 300)
        # Need: b ends 1850+1000, gap 350 = 3200 vs c at 2900 -> 300.
        self.assertEqual(shifts, {("b", 0): 500, ("c", 0): 300})

    def test_shift_returns_to_zero_after_enough_slack(self) -> None:
        spans = [span("a", 0, 1500), span("b", 1, 1000), span("c", 2, 1000)]
        positions = {("a", 0): 0, ("b", 0): 1350, ("c", 0): 2700 + 900}
        resolved, shifts = resolve_overlaps(spans, positions)
        self.assertEqual(resolved[("c", 0)], 3600)
        self.assertNotIn(("c", 0), shifts)

    def test_chunks_of_one_turn_and_missing_positions(self) -> None:
        spans = [span("a", 0, 1000, chunk=0), span("a", 0, 500, chunk=1), span("n", 1, 500)]
        positions = {("a", 0): 0, ("a", 1): 1350}
        resolved, shifts = resolve_overlaps(spans, positions)
        self.assertEqual(resolved, positions)  # "n" has no stored position: nothing to compare
        self.assertEqual(shifts, {})

    def test_summary_groups_contiguous_turns(self) -> None:
        shifts = {("a", 0): 100, ("b", 0): 300, ("d", 0): 50}
        runs = summarize(shifts, {"a": 0, "b": 1, "c": 2, "d": 3})
        self.assertEqual(runs, [
            {"first_turn": 0, "last_turn": 1, "max_shift_ms": 300},
            {"first_turn": 3, "last_turn": 3, "max_shift_ms": 50},
        ])


def segment(index: int, chunk: int, start: int, speech: int) -> dict:
    return {"chunk_index": chunk, "segment_wav": f"{index}.wav", "duration_ms": speech,
            "speech_duration_ms": speech, "start_ms": start, "end_ms": start + speech,
            "gap_after_ms": 350, "checksum": "x"}


class FixEpisodeTests(TestCase):
    def test_rewrites_manifest_state_and_timing_digest_once(self) -> None:
        with TemporaryDirectory() as directory:
            root = Path(directory)
            turns = []
            for index, (start, speech) in enumerate([(0, 1500), (1350, 1000), (2700, 1000)]):
                seg = segment(index, 0, start, speech)
                turns.append({"turn_index": index, "turn_id": f"t{index}", "speaker_id": "s",
                              "segments": [seg], "start_ms": start, "end_ms": start + speech})
            (root / "episode_manifest.json").write_text(json.dumps({"turns": turns}))
            (root / "render_state.json").write_text(json.dumps({"segments": [
                {"turn_id": f"t{i}", "chunk_index": 0, "start_ms": t["start_ms"]} for i, t in enumerate(turns)]}))
            (root / "word_timings.json").write_text(json.dumps({"manifest_sha256": "old", "turns": {}}))

            dry = fix_episode(root, dry_run=True)
            self.assertEqual(dry["applied"], False)
            self.assertEqual(json.loads((root / "word_timings.json").read_text())["manifest_sha256"], "old")

            result = fix_episode(root)
            self.assertTrue(result["applied"])
            manifest_raw = (root / "episode_manifest.json").read_bytes()
            manifest = json.loads(manifest_raw)
            starts = [t["start_ms"] for t in manifest["turns"]]
            ends = [t["end_ms"] for t in manifest["turns"]]
            self.assertEqual(starts[0], 0)
            for index in range(2):
                self.assertGreaterEqual(starts[index + 1], ends[index] + 350)
            state = json.loads((root / "render_state.json").read_text())
            self.assertEqual([s["start_ms"] for s in state["segments"]], starts)
            digest = json.loads((root / "word_timings.json").read_text())["manifest_sha256"]
            self.assertEqual(digest, hashlib.sha256(manifest_raw).hexdigest())
            self.assertTrue((root / "episode_manifest.before-overlaps.json").exists())

            self.assertEqual(fix_episode(root)["shifted_segments"], 0)


class WordOffsetTests(TestCase):
    def test_words_in_a_later_chunk_follow_that_chunk(self) -> None:
        with TemporaryDirectory() as directory:
            root = Path(directory)
            # t0 overruns by 500 ms. t1 chunk 0 moves with it; t1 chunk 1 had 300 ms of slack,
            # so it moves by only 200 ms and sits 300 ms closer to its own turn start.
            t0 = {"turn_index": 0, "turn_id": "t0", "speaker_id": "s", "start_ms": 0, "end_ms": 1500,
                  "segments": [segment(0, 0, 0, 1500)]}
            t1 = {"turn_index": 1, "turn_id": "t1", "speaker_id": "s", "start_ms": 1350, "end_ms": 3500,
                  "segments": [segment(1, 0, 1350, 1000), segment(1, 1, 3000, 500)]}
            (root / "episode_manifest.json").write_text(json.dumps({"turns": [t0, t1]}))
            words = [{"text": "a", "start_ms": 0, "end_ms": 400},
                     {"text": "b", "start_ms": 1700, "end_ms": 2000}]
            (root / "word_timings.json").write_text(
                json.dumps({"manifest_sha256": "old", "turns": {"t1": words}}))

            fix_episode(root)

            manifest = json.loads((root / "episode_manifest.json").read_text())
            segments = manifest["turns"][1]["segments"]
            self.assertEqual([s["start_ms"] for s in segments], [1850, 3200])
            timings = json.loads((root / "word_timings.json").read_text())
            first, second = timings["turns"]["t1"]
            self.assertEqual((first["start_ms"], first["end_ms"]), (0, 400))
            self.assertEqual((second["start_ms"], second["end_ms"]), (1400, 1700))
            self.assertEqual(second["start_ms"] + manifest["turns"][1]["start_ms"], 3250)
