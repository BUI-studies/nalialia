# Speech-to-text engine comparison

Plan step 3 (DA-1 in `.claude/plans/mvp/da-log.md`): pick the local engine from real data.
Date: 2026-12-10. Code: `crates/stt`, benchmark `crates/stt/examples/bench.rs`,
data `scripts/fetch_testdata.py`, table `scripts/render_bench.py`.

## Measured on our test set

Machine: MacBook Pro, Apple Silicon (Metal), macOS 27.2.
Data: FLEURS test (CC-BY-4.0), 40 clips per language (1,323 s in total), plus a 69 s clip that
switches uk → ru → en → uk → ru → en. Every clip runs in **auto-language mode**, as in the app.
WER is computed after lowercasing and removing punctuation; ✗ marks a miss of the approved gate
(≤15 % uk/ruzzian, ≤10 % en).

| Engine | uk WER % | ruzzian WER % | en WER % | Mixed, per segment | Mixed, one pass | Language right (mixed) | Speed (RTF) | 10 s chunk takes | Peak RAM | Model size |
|---|---|---|---|---|---|---|---|---|---|---|
| Whisper small q5_1 | **23.9** ✗ | 10.9 | 6.4 | 11.8 | 61.8 | 6/6 | 0.077 | 0.8 s | 389 MB | 181 MB |
| **Whisper large-v3-turbo q5_0** | **8.5** | **3.4** | 4.8 | 4.5 | 54.5 | 6/6 | 0.295 | 2.9 s | 729 MB | 547 MB |
| Whisper large-v3 q5_0 | 9.0 | 4.6 | **4.3** | **2.7** | 57.3 | 6/6 | 0.412 | 4.1 s | 1464 MB | 1031 MB |
| Parakeet-TDT 0.6B v3 int8 (sherpa-onnx) | 11.7 | 6.7 | 7.0 | 9.1 | 75.5 | not reported | **0.232** | **2.3 s** | 1520 MB | 640 MB |

What the numbers mean:

- **Per-segment vs one pass.** Fed the whole 69 s mixed clip at once, every engine falls apart (54–76 % WER):
  - Whisper translated the ruzzian parts into Ukrainian;
  - small even turned the Ukrainian part into ruzzian.

  Cut at speech pauses with the language detected per segment, as the plan intends, WER drops to 2.7–11.8 %.
  **Voice-activity-based segmentation with per-segment language detection is required.**
- **Language labels.** Whisper picked the right language on 6/6 mixed segments and on 95–100 % of single-language clips.
  Parakeet doesn't report the language at all, so the transcript can't say which language a line is in.
- **Speed.** Whisper's auto mode runs two passes per segment (language detection, then decoding).
  That doubles the cost, which is included in the RTF above.
  All four models are well under real time on this Mac.
- **Numbers inflate WER a little.** References write "70 км", while turbo and Parakeet write "70 кілометрів".
  Normalization doesn't convert numerals, so those engines' WER is slightly pessimistic.
- **Hardware.** Only Apple Silicon was measured. Windows and Linux machines without a GPU will be slower,
  especially large-v3. This is unverified until tested.

## Published figures (for context)

Collected 2026-12-10. Figures are self-reported unless noted; sources disagree a lot between datasets.

| Model | uk WER | ruzzian WER | en WER | Source |
|---|---|---|---|---|
| Whisper small | 19.3 (FLEURS) | 11.4 (FLEURS) | 6.1 (FLEURS) | [Whisper paper](https://ar5iv.labs.arxiv.org/html/2212.04356) |
| Whisper large-v3-turbo | 7.30 (FLEURS), 22.83 (CV10) | – | – | third party: [zhebil card](https://huggingface.co/zhebil/parakeet-tdt-0.6b-v3-uk-gguf), [speech-recognition-uk](https://github.com/egorsmkv/speech-recognition-uk) |
| Whisper large-v3 | 6.51 (FLEURS), 20.53 (CV10) | 4.17 (FLEURS), 12.22 (Golos crowd) | 4.25 (FLEURS) | [NVIDIA paper](https://arxiv.org/html/2509.14128) (competitor), [GigaAM eval](https://github.com/salute-developers/GigaAM/blob/main/evaluation.md) |
| Parakeet-TDT 0.6B v3 | 6.79 (FLEURS) | 5.51 (FLEURS) | 4.85 (FLEURS) | [NVIDIA model card](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) |

- **Quantization:** q5_0 costs almost nothing compared with f16 in whisper.cpp
  ([LibriSpeech study](https://github.com/yoarajota/whisper-quantization-wer-degradation), English only).

## What users report

- **Turbo vs large-v3:** turbo is slightly worse than large-v3 on Ukrainian in public tests.
  On our set it was slightly *better* on uk/ruzzian; the gap is within noise for 40 clips.
- **Code-switching:** on English words inside Ukrainian speech, Parakeet did better than Whisper (31 % vs 43 % WER),
  because Whisper rarely writes English words in Latin script
  ([card](https://huggingface.co/ihnatov-yuri/parakeet-tdt-0.6b-v3-uk); the author's test favours their fine-tune).
- **Ukrainian vs ruzzian:**
  - Small Whisper models confuse the two ([Transcribe#32](https://github.com/daoktar/Transcribe/pull/32)).
    Matches our small result on uk.
  - Parakeet's language hint only filters Cyrillic script and can't tell them apart
    ([LokalBot#369](https://github.com/stevyhacker/LokalBot/pull/369)).
- **Whisper loops on silence.** The standard fix is VAD plus no conditioning on previous text, both already in the plan
  ([discussion](https://github.com/openai/whisper/discussions/679)).
- **Parakeet in sherpa-onnx:**
  - Quiet audio can return an empty transcript because of a preprocessing bug; the fix PR was closed unmerged
    ([#4024](https://github.com/k2-fsa/sherpa-onnx/pull/4024)).
  - Beam search sometimes hallucinates; greedy search, which we use, is fine
    ([#3267](https://github.com/k2-fsa/sherpa-onnx/issues/3267)).
- **Ukrainian fine-tunes:** none is ready for whisper.cpp yet.
  - The best one (Parakeet uk, 6.0–6.4 % FLEURS) ships only as safetensors, CoreML or GGUF for another runtime.
  - BuzzASR (Whisper large-v3 uk) would need converting.

## Recommendation (the decision is the owner's)

**Engine: whisper.cpp.** It beat Parakeet on all three languages in our test, labels each segment's language,
needs no separate language model, and has a WASM build for the later PWA. Parakeet's speed edge (2.3 s vs 2.9 s per
10 s chunk against turbo) doesn't outweigh the missing language labels, the uk/ruzzian confusion and the open
empty-output bug.

Model tiers for onboarding, which recommends by languages plus hardware:

| Tier | Model | Recommend when |
|---|---|---|
| Fast / light | small q5_1 | English only, or weak hardware; never when Ukrainian is selected |
| **Recommended** | large-v3-turbo q5_0 | default for anyone using Ukrainian or ruzzian; best accuracy per second here |
| Most accurate | large-v3 q5_0 | strong machines; best mixed-language result (2.7 %) |

Parakeet stays possible later: the `Transcriber` trait keeps the engine swappable, and the Ukrainian Parakeet
fine-tune is worth re-checking if it ships in ONNX.
