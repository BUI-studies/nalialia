#!/usr/bin/env python3
"""Download a small FLEURS test set and build a mixed-language clip.

    python3 -I scripts/fetch_testdata.py [--per-lang 40]

Writes into testdata/ (gitignored):
  fleurs/<lang>/<id>.wav    16 kHz mono float32 clips, one per distinct sentence
  manifest.jsonl            {"path", "lang", "ref"} per clip
  mixed.wav, mixed.json     uk -> ru -> en -> uk -> ru -> en with gaps, plus
                            reference segments (start, end, lang, speaker, text)
  ATTRIBUTION.md            FLEURS is CC-BY-4.0 (Google)

The audio archives are read as a stream and the download stops as soon as the
wanted clips are found, so only a fraction of each ~400 MB archive is fetched.
Standard library only.
"""

from __future__ import annotations

import argparse
import csv
import io
import json
import tarfile
import struct
import urllib.request
from pathlib import Path

BASE = "https://huggingface.co/datasets/google/fleurs/resolve/main/data"
LANGS = {"uk_ua": "uk", "ru_ru": "ru", "en_us": "en"}
GAP_SECONDS = 0.6
RATE = 16_000

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "testdata"


def fetch(url: str) -> urllib.request.addinfourl:
    req = urllib.request.Request(url, headers={"User-Agent": "nalialia-testdata/0.1"})
    return urllib.request.urlopen(req, timeout=60)


def pick_rows(fleurs_lang: str, per_lang: int) -> dict[str, dict]:
    """One clip per distinct sentence, so the set covers `per_lang` sentences."""
    with fetch(f"{BASE}/{fleurs_lang}/test.tsv") as r:
        text = r.read().decode("utf-8")
    picked: dict[str, dict] = {}
    seen_sentences: set[str] = set()
    for row in csv.reader(io.StringIO(text), delimiter="\t", quoting=csv.QUOTE_NONE):
        sentence_id, filename, raw = row[0], row[1], row[2]
        if sentence_id in seen_sentences:
            continue
        seen_sentences.add(sentence_id)
        picked[filename] = {"sentence_id": sentence_id, "ref": raw}
    # Keep the archive order cheap: we stop streaming once all are found, so
    # take every sentence and trim after extraction.
    return picked


def extract(fleurs_lang: str, wanted: dict[str, dict], per_lang: int) -> list[dict]:
    lang_dir = OUT / "fleurs" / fleurs_lang
    lang_dir.mkdir(parents=True, exist_ok=True)
    found: list[dict] = []
    with fetch(f"{BASE}/{fleurs_lang}/audio/test.tar.gz") as r:
        with tarfile.open(fileobj=r, mode="r|gz") as tar:
            for member in tar:
                name = Path(member.name).name
                if not member.isfile() or name not in wanted:
                    continue
                data = tar.extractfile(member).read()
                path = lang_dir / name
                path.write_bytes(data)
                found.append({"path": str(path.relative_to(ROOT)), "lang": LANGS[fleurs_lang],
                              "ref": wanted[name]["ref"], "file": name})
                print(f"  {fleurs_lang}: {len(found)}/{per_lang}", end="\r", flush=True)
                if len(found) >= per_lang:
                    break  # closing the response stops the download
    print()
    return found


def read_wav(path: Path) -> bytes:
    """Returns raw 32-bit float samples. FLEURS ships IEEE-float WAVs, which
    the stdlib `wave` module cannot read, so parse the RIFF chunks directly."""
    data = path.read_bytes()
    if data[:4] != b"RIFF" or data[8:12] != b"WAVE":
        raise SystemExit(f"{path}: not a WAV file")
    pos, fmt, frames = 12, None, None
    while pos + 8 <= len(data):
        cid, size = data[pos:pos + 4], struct.unpack("<I", data[pos + 4:pos + 8])[0]
        body = data[pos + 8:pos + 8 + size]
        if cid == b"fmt ":
            fmt = struct.unpack("<HHIIHH", body[:16])
        elif cid == b"data":
            frames = body
        pos += 8 + size + (size & 1)
    if fmt is None or frames is None:
        raise SystemExit(f"{path}: missing fmt or data chunk")
    tag, channels, rate, _, _, bits = fmt
    if (tag, channels, rate, bits) != (3, 1, RATE, 32):
        raise SystemExit(f"{path}: expected 16 kHz mono float32, got tag {tag}, "
                         f"{channels} ch, {rate} Hz, {bits}-bit")
    return frames


def write_wav_f32(path: Path, frames: bytes) -> None:
    header = struct.pack("<4sI4s4sIHHIIHH4sI", b"RIFF", 36 + len(frames), b"WAVE", b"fmt ", 16,
                         3, 1, RATE, RATE * 4, 4, 32, b"data", len(frames))
    path.write_bytes(header + frames)


def build_mixed(clips: dict[str, list[dict]]) -> None:
    order = ["uk", "ru", "en", "uk", "ru", "en"]
    next_index = {lang: 0 for lang in clips}
    gap = b"\x00\x00\x00\x00" * int(GAP_SECONDS * RATE)
    pcm = bytearray()
    segments = []
    for lang in order:
        clip = clips[lang][next_index[lang]]
        next_index[lang] += 1
        frames = read_wav(ROOT / clip["path"])
        start = len(pcm) / 4 / RATE
        pcm += frames
        segments.append({"start": round(start, 3), "end": round(len(pcm) / 4 / RATE, 3),
                         "lang": lang, "speaker": clip["file"], "text": clip["ref"]})
        pcm += gap
    write_wav_f32(OUT / "mixed.wav", bytes(pcm))
    (OUT / "mixed.json").write_text(json.dumps(segments, ensure_ascii=False, indent=2), "utf-8")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--per-lang", type=int, default=40)
    args = parser.parse_args()

    OUT.mkdir(exist_ok=True)
    by_lang: dict[str, list[dict]] = {}
    with (OUT / "manifest.jsonl").open("w", encoding="utf-8") as manifest:
        for fleurs_lang, lang in LANGS.items():
            print(f"{fleurs_lang}: reading transcripts")
            wanted = pick_rows(fleurs_lang, args.per_lang)
            clips = extract(fleurs_lang, wanted, args.per_lang)
            by_lang[lang] = clips
            for c in clips:
                manifest.write(json.dumps({"path": c["path"], "lang": c["lang"], "ref": c["ref"]},
                                          ensure_ascii=False) + "\n")
    build_mixed(by_lang)
    (OUT / "ATTRIBUTION.md").write_text(
        "Audio and transcripts: FLEURS (Google), CC-BY-4.0.\n"
        "https://huggingface.co/datasets/google/fleurs\n"
        "mixed.wav is a concatenation of FLEURS test clips.\n", "utf-8")
    total = sum(len(v) for v in by_lang.values())
    print(f"done: {total} clips + mixed.wav in {OUT.relative_to(ROOT)}/")


if __name__ == "__main__":
    main()
