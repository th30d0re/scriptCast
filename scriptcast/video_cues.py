"""Picture cues for a rendered episode: which video clip covers which span.

Shot N of the episode's shot list sits on turn N. A shot that `Holds` another
keeps that shot's picture, so each run clip (`video/runs/<res>/<primary>.mp4`)
covers from its first shot's turn to the next run's first turn, the same rule
the app's picture uses.
"""

from __future__ import annotations

import json
import re
import subprocess
import tomllib
from pathlib import Path

from scriptcast.tools import shotspec

RESOLUTIONS = ("3840x2160@30", "1920x1080@30")


def project_root(episode_dir: Path) -> Path | None:
    for parent in (episode_dir, *episode_dir.parents):
        if (parent / "scriptcast.toml").is_file():
            return parent
    return None


def shot_list_path(root: Path, episode_id: str) -> Path | None:
    config = tomllib.loads((root / "scriptcast.toml").read_text(encoding="utf-8"))
    youtube = config.get("youtube") or {}
    listed = (youtube.get("by_episode") or {}).get(episode_id) or youtube.get("shots")
    if not listed:
        return None
    path = Path(listed)
    return path if path.is_absolute() else root / path


def _primary(shot: shotspec.Shot) -> str:
    return shot.fields.get("Holds", "").strip().strip("`") or shot.id


def probe(path: Path) -> dict:
    """Width, height and length of a video file."""
    try:
        out = subprocess.run(
            ["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
             "stream=width,height:format=duration", "-of", "json", str(path)],
            check=True, capture_output=True, text=True,
        ).stdout
    except FileNotFoundError as exc:
        raise ValueError("ffprobe is not installed; it is needed to read video sizes") from exc
    except subprocess.CalledProcessError as exc:
        raise ValueError(f"Cannot read video {path}: {exc.stderr.strip()}") from exc
    data = json.loads(out)
    stream = (data.get("streams") or [{}])[0]
    return {
        "width": int(stream.get("width") or 0),
        "height": int(stream.get("height") or 0),
        "source_s": float((data.get("format") or {}).get("duration") or 0),
    }


def picture_cues(episode_dir: Path, manifest: dict) -> tuple[list[dict], list[str]]:
    """Cues for the timeline, and a note for every shot run that has no clip."""
    episode_id = manifest["episode_id"]
    root = project_root(episode_dir)
    if root is None:
        raise ValueError("No scriptcast.toml above the episode, so the shot list is unknown")
    listing = shot_list_path(root, episode_id)
    if listing is None or not listing.is_file():
        raise ValueError(f"No shot list is configured for {episode_id}")
    shots = shotspec.parse(listing)
    turns = manifest["turns"]
    if len(shots) != len(turns):
        raise ValueError(
            f"The shot list has {len(shots)} shots but the episode has {len(turns)} turns"
        )
    starts: list[tuple[str, int]] = []
    seen: set[str] = set()
    for shot, turn in zip(shots, turns):
        primary = _primary(shot)
        if primary not in seen:
            seen.add(primary)
            starts.append((primary, int(turn["start_ms"])))
    end_ms = max(int(turn["end_ms"]) for turn in turns)
    cues: list[dict] = []
    missing: list[str] = []
    for i, (primary, start) in enumerate(starts):
        stop = starts[i + 1][1] if i + 1 < len(starts) else end_ms
        clip = next(
            (p for res in RESOLUTIONS
             if (p := episode_dir / "video" / "runs" / res / f"{primary}.mp4").is_file()),
            None,
        )
        if clip is None:
            missing.append(primary)
            continue
        cues.append({"start_ms": start, "end_ms": stop, "src": clip, **probe(clip)})
    return cues, missing


def sequence_size(cues: list[dict]) -> tuple[int, int]:
    """The largest picture size, so 4K runs are not scaled down."""
    sizes = [(c["width"], c["height"]) for c in cues if c.get("width") and c.get("height")]
    return max(sizes, key=lambda s: s[0] * s[1]) if sizes else (1920, 1080)
