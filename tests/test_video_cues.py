import tempfile
from pathlib import Path
from unittest import TestCase
from unittest.mock import patch

from scriptcast import video_cues

SHOTS = """## S00-01 — Title
- **Render:** `figma:a`

## S00-02 — Second
- **Render:** `figma:b`
- **Holds:** `S00-01`

## S00-03 — Third
- **Render:** `figma:c`
"""


class PictureCueTests(TestCase):
    def _episode(self, root: Path, with_clips: tuple[str, ...]) -> tuple[Path, dict]:
        (root / "scriptcast.toml").write_text(
            '[youtube.by_episode]\nep = "shots.md"\n', encoding="utf-8"
        )
        (root / "shots.md").write_text(SHOTS, encoding="utf-8")
        episode = root / "outputs" / "ep"
        for name in with_clips:
            clip = episode / "video" / "runs" / "1920x1080@30" / f"{name}.mp4"
            clip.parent.mkdir(parents=True, exist_ok=True)
            clip.write_bytes(b"x")
        manifest = {"episode_id": "ep", "turns": [
            {"start_ms": 0, "end_ms": 1000}, {"start_ms": 1000, "end_ms": 2500},
            {"start_ms": 2500, "end_ms": 4000}]}
        return episode, manifest

    def test_a_held_shot_extends_the_run_to_the_next_run(self) -> None:
        with tempfile.TemporaryDirectory() as tmp, patch.object(
            video_cues, "probe", return_value={"width": 1920, "height": 1080, "source_s": 9.0}
        ):
            episode, manifest = self._episode(Path(tmp), ("S00-01", "S00-03"))
            cues, missing = video_cues.picture_cues(episode, manifest)
        self.assertEqual([(c["start_ms"], c["end_ms"]) for c in cues], [(0, 2500), (2500, 4000)])
        self.assertEqual(missing, [])

    def test_runs_without_a_clip_are_reported_not_invented(self) -> None:
        with tempfile.TemporaryDirectory() as tmp, patch.object(
            video_cues, "probe", return_value={"width": 3840, "height": 2160, "source_s": 9.0}
        ):
            episode, manifest = self._episode(Path(tmp), ("S00-03",))
            cues, missing = video_cues.picture_cues(episode, manifest)
        self.assertEqual(len(cues), 1)
        self.assertEqual(missing, ["S00-01"])
        self.assertEqual(video_cues.sequence_size(cues), (3840, 2160))

    def test_shot_and_turn_counts_must_match(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            episode, manifest = self._episode(Path(tmp), ())
            manifest["turns"].pop()
            with self.assertRaisesRegex(ValueError, "3 shots but the episode has 2 turns"):
                video_cues.picture_cues(episode, manifest)
