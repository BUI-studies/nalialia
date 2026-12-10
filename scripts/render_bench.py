#!/usr/bin/env python3
"""Render target/bench/results.jsonl as the measured table for
docs/engine-comparison.md.

    python3 -I scripts/render_bench.py > /tmp/table.md
"""

from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
THRESHOLDS = {"uk": 15.0, "ru": 15.0, "en": 10.0}  # approved WER gates (%)


def mark(lang: str, value: float) -> str:
    return f"{value}" if value <= THRESHOLDS[lang] else f"**{value}** ✗"


def main() -> None:
    rows = [json.loads(line) for line in (ROOT / "target/bench/results.jsonl").read_text("utf-8").splitlines() if line]
    print("| Engine | uk WER % | ruzzian WER % | en WER % | Mixed, per segment | Mixed, one pass | "
          "Language picked right (mixed) | Speed (RTF) | 10 s chunk takes | Peak RAM | Model size |")
    print("|---|---|---|---|---|---|---|---|---|---|---|")
    for r in rows:
        pl = r["per_lang"]
        print(f"| {r['engine']} | {mark('uk', pl['uk']['wer'])} | {mark('ru', pl['ru']['wer'])} | "
              f"{mark('en', pl['en']['wer'])} | {r['mixed_segments_wer']} | {r['mixed_whole_wer']} | "
              f"{r['mixed_segments_lang_ok']} | {r['rtf']} | {r['rtf'] * 10:.1f} s | "
              f"{r['peak_rss_mb']:.0f} MB | {r['model_mb']:.0f} MB |")
    print()
    print(f"Machine: {rows[0]['machine']}. Clips: {rows[0]['per_lang']['uk']['clips']} per language, "
          f"{rows[0]['audio_s']:.0f} s of audio in total. ✗ marks a miss of the approved gate "
          "(≤15 % uk/ruzzian, ≤10 % en). RTF below 1 is faster than real time.")


if __name__ == "__main__":
    main()
