"""Find within-word stutters with the phoneme recognizer used by stress_check."""
from __future__ import annotations

import argparse
import difflib
import json
import sys
from pathlib import Path

import numpy
import soundfile

from scriptcast.pronunciation import _g2p
from scriptcast.tool_json import JsonArgumentParser, emit, run_json
from scriptcast.tools.stress_check import (
    _RATE,
    _load_16k,
    _recognizer,
    from_espeak,
    from_misaki,
)

_MAX_RUN = 6
_MIN_RUN = 3
_VOWELS = {"i", "ɪ", "ɛ", "æ", "ə", "ʌ", "ɑ", "ɔ", "ʊ", "u", "eɪ", "aɪ", "oʊ", "aʊ", "ɔɪ", "a"}
_FOLD = {
    "ᵻ": "ɪ", "ɐ": "ə", "ʌ": "ə", "ɒ": "ɑ", "ɑ": "ɔ",
    "e": "eɪ", "o": "oʊ",
}


def _fold(phone: str) -> str:
    """Fold the close vowel variants used by the measured prototype."""
    return _FOLD.get(phone.replace("ː", ""), phone.replace("ː", ""))


def _edit_distance(left: list[str], right: list[str]) -> int:
    previous = list(range(len(right) + 1))
    for row, a in enumerate(left, 1):
        current = [row]
        for column, b in enumerate(right, 1):
            current.append(min(
                previous[column] + 1,
                current[column - 1] + 1,
                previous[column - 1] + (a != b),
            ))
        previous = current
    return previous[-1]


def _script_repeats(pattern: list[str], expected: list[str]) -> bool:
    """Whether the script has two adjacent near-matches for a heard run.

    The recognizer consistently drops a consonant in both instances of phrases
    such as "twenty twenty". Requiring the script to contain the *exact* heard
    run therefore mistakes those scripted repetitions for stutters. One edit
    per half preserves that measured case without admitting L=2 matches.
    """
    length = len(pattern)
    sizes = range(max(_MIN_RUN, length - 1), length + 2)
    for first in range(len(expected)):
        for first_size in sizes:
            first_end = first + first_size
            if first_end > len(expected):
                continue
            if _edit_distance(expected[first:first_end], pattern) > 1:
                continue
            for gap in range(3):
                second = first_end + gap
                for second_size in sizes:
                    second_end = second + second_size
                    if second_end <= len(expected) and _edit_distance(
                        expected[second:second_end], pattern
                    ) <= 1:
                        return True
    return False


def _recognize_timed(audio: numpy.ndarray, offset_s: float = 0.0) -> list[tuple[str, float]]:
    """Decode phonemes and retain the time of each CTC token."""
    torch, extractor, model, vocab, blocked = _recognizer()
    values = extractor(audio, sampling_rate=_RATE, return_tensors="pt").input_values
    with torch.no_grad():
        logits = model(values).logits[0]
        logits[..., blocked] = float("-inf")
        ids = logits.argmax(-1).tolist()
    step = len(audio) / _RATE / max(1, len(ids))
    out: list[tuple[str, float]] = []
    previous = None
    for frame, token_id in enumerate(ids):
        token = vocab.get(token_id)
        if token_id != previous and token not in (None, "<pad>", "<s>", "</s>", "<unk>"):
            at_s = offset_s + frame * step
            out.extend((_fold(phone), at_s) for phone in from_espeak(token))
        previous = token_id
    return out


def _audio_chunks(audio: numpy.ndarray) -> list[tuple[int, int]]:
    """Split near each 20-second boundary at the quietest nearby 50 ms."""
    chunks: list[tuple[int, int]] = []
    start = 0
    target = 20 * _RATE
    search = 2 * _RATE
    frame = _RATE // 20
    while start < len(audio):
        end = min(len(audio), start + target)
        if end < len(audio):
            lo = max(start + frame, end - search)
            levels = [
                float(numpy.abs(audio[i : i + frame]).mean())
                for i in range(lo, end, frame)
            ]
            end = lo + int(numpy.argmin(levels)) * frame + frame // 2
        if end - start < _RATE // 5:
            break
        chunks.append((start, end))
        start = end
    return chunks


def recognize_file(path: Path) -> tuple[list[str], list[float]]:
    audio = _load_16k(path)
    decoded: list[tuple[str, float]] = []
    for start, end in _audio_chunks(audio):
        decoded.extend(_recognize_timed(audio[start:end], start / _RATE))
    return [phone for phone, _ in decoded], [at_s for _, at_s in decoded]


def expected_phones(text: str) -> tuple[list[str], list[int], list[str]]:
    """Misaki phonemes, their script-word owners, and the script words."""
    _, tokens = _g2p()(text)
    spoken = [(token.text, token.phonemes) for token in tokens if token.phonemes]
    words = [word for word, _ in spoken]
    phones: list[str] = []
    owners: list[int] = []
    for owner, (_word, phonemes) in enumerate(spoken):
        units = [
            _fold(phone)
            for phone in from_misaki(phonemes)
            if any(character.isalpha() for character in phone)
        ]
        phones.extend(units)
        owners.extend([owner] * len(units))
    return phones, owners, words


def find_stutters(
    expected: list[str],
    heard: list[str],
    times: list[float] | None = None,
    owners: list[int] | None = None,
    words: list[str] | None = None,
) -> list[dict]:
    """Apply the measured L>=3, vowel-bearing, immediate-repeat rule."""
    expected = [_fold(phone) for phone in expected]
    heard = [_fold(phone) for phone in heard]
    times = times or [0.0] * len(heard)
    matcher = difflib.SequenceMatcher(None, expected, heard, autojunk=False)
    heard_to_expected: dict[int, int] = {}
    for block in matcher.get_matching_blocks():
        for offset in range(block.size):
            heard_to_expected[block.b + offset] = block.a + offset

    hits: list[dict] = []
    skip_until = -1
    for start in range(len(heard)):
        if start < skip_until:
            continue
        length = next(
            (
                size
                for size in range(_MAX_RUN, _MIN_RUN - 1, -1)
                if start + 2 * size <= len(heard)
                and heard[start : start + size] == heard[start + size : start + 2 * size]
                and any(phone in _VOWELS for phone in heard[start : start + size])
            ),
            None,
        )
        if length is None:
            continue
        nearby = [
            heard_to_expected[index]
            for index in range(max(0, start - 10), min(len(heard), start + 2 * length + 10))
            if index in heard_to_expected
        ]
        if not nearby:
            continue
        lo, hi = max(0, min(nearby) - 2), min(len(expected), max(nearby) + 3)
        pattern = heard[start : start + length]
        local_expected = expected[lo:hi]
        repeats_in_script = _script_repeats(pattern, local_expected)
        unmatched = sum(
            index not in heard_to_expected
            for index in range(start, start + 2 * length)
        )
        heard_span = min(len(heard), start + 2 * length + 10) - max(0, start - 10)
        script_span = max(nearby) - min(nearby) + 1
        extra = max(unmatched, heard_span - script_span)
        if repeats_in_script or extra < length:
            continue
        expected_index = heard_to_expected.get(start + length)
        if expected_index is None:
            expected_index = heard_to_expected.get(start)
        if expected_index is None:
            expected_index = nearby[len(nearby) // 2]
        word = ""
        if owners and words and expected_index < len(owners) and owners[expected_index] < len(words):
            word = words[owners[expected_index]]
        hits.append({
            "word": word,
            "at_s": round(times[start], 2),
            "heard": "".join(pattern),
        })
        skip_until = start + 2 * length
    return hits


def check_files(paths: list[Path], text: str) -> list[dict]:
    """Check one text spoken across one or more files, timed as if joined."""
    expected, owners, words = expected_phones(text)
    heard: list[str] = []
    times: list[float] = []
    offset = 0.0
    for path in paths:
        phones, at = recognize_file(path)
        heard += phones
        times += [offset + t for t in at]
        offset += soundfile.info(str(path)).duration
    return find_stutters(expected, heard, times, owners, words)


def _print_hit(hit: dict) -> None:
    prefix = f"{hit['id']}: " if hit.get("id") else ""
    print(f"{prefix}{hit['word']} at {hit['at_s']:.2f}s [{hit['heard']}]")


def _run(args: argparse.Namespace) -> int:
    all_hits: list[dict] = []
    if args.manifest:
        manifest = json.loads(args.manifest.read_text())
        items = manifest.get("items", [])
        for index, item in enumerate(items, 1):
            print(f"[{index}/{len(items)}] {item['id']}", file=sys.stderr, flush=True)
            path = args.manifest.parent / item["file"]
            for hit in check_files([path], item["text"]):
                all_hits.append({"id": item["id"], **hit})
    else:
        all_hits = check_files(args.wav, args.text)
    if args.json:
        emit({"stutters": all_hits})
        return 0
    for hit in all_hits:
        _print_hit(hit)
    return 1 if all_hits else 0


def main() -> int:
    parser = JsonArgumentParser(json_flags=("--json",))
    parser.add_argument("wav", type=Path, nargs="*")
    parser.add_argument("--text")
    parser.add_argument("--manifest", type=Path)
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
    if bool(args.manifest) == bool(args.wav):
        parser.error("provide either WAV or --manifest")
    if args.wav and not args.text:
        parser.error("--text is required with WAV")
    return run_json(bool(args.json), lambda: _run(args))


if __name__ == "__main__":
    raise SystemExit(main())
