# Speaker diarization

Plan step 4. Date: 2026-12-10. Code: `crates/diarize`, benchmark `crates/diarize/examples/der.rs`.
Machine: MacBook Pro, Apple Silicon, macOS 27.2 (CPU inference through onnxruntime).

## Test

**AMI meeting ES2004a** (test split): 17.5 min, 4 participants, real meeting with crosstalk.
- Mixed-headset audio, CC BY 4.0.
- Reference annotation: `only_words` RTTM from pyannote/AMI-diarization-setup (Apache-2.0).
- Diarization is largely language-independent; a Ukrainian multi-speaker test set with speaker labels
  wasn't available. **Unverified for Ukrainian and ruzzian speakers.**

DER (diarization error rate) = missed speech + false alarm + speaker confusion, as a share of reference
speech, scored at 10 ms with no collar.

## Pipeline

1. Silero VAD cuts speech at pauses: at least 0.5 s of silence, at most 15 s per segment.
2. Inside each segment, voice embeddings are computed on **3 s windows every 1.5 s**.
   Whole 15 s segments mix several people: the first test gave 37 % DER and 11 speakers instead of 4.
3. **Live:** each window joins the most similar known speaker (cosine ≥ threshold) or starts a new one.
4. **End of session:** all windows are re-clustered at once (agglomerative, average linkage).
   Then speakers with under 10 s of speech are folded into the nearest real speaker.
   Spurious "micro-speakers" come from laughs, noise and crosstalk.
   **The embeddings are deleted right after this step (DA-3).**
5. The microphone track is always "me" and is never clustered.

## Results (best settings)

| Mode | Model | DER % | Missed % | False alarm % | **Confusion %** | Speakers (true 4) |
|---|---|---|---|---|---|---|
| Live | 3D-Speaker CAM++, 3 s windows, threshold 0.3 | 30.0 | 22.0 | 3.6 | **4.4** | 10 |
| End of session + cleanup | 3D-Speaker CAM++, 3 s windows, threshold 0.4 | 28.0 | 22.0 | 3.6 | **2.4** | **4** |
| End of session + cleanup | WeSpeaker ResNet34-LM, 1.5 s windows, threshold 0.4 | 27.6 | — | — | — | **4** |
| First attempt: 15 s segments, no windows | WeSpeaker | 37.2 | — | — | — | 11 |
| sherpa-onnx pyannote pipeline (file mode) | WeSpeaker, threshold 0.5 | 58.1 | — | — | — | 36 |

What the numbers mean:

- **Most of the "missed" share is overlapping speech.** In this meeting, 28 % of reference speaker-time is overlap.
  A system that gives each moment one speaker misses at least **14.7 %** by definition.
  The rest of the missed share (about 7 %) is short backchannels ("yeah", "mm-hmm") that the VAD skips.
- **Confusion is what a transcript reader notices.** It is a line attributed to the wrong person:
  2.4 % after the session, 4.4 % live.
- **Live runs over-split.** It found 10 speakers instead of 4, because a speaker's first few windows can look
  like a new person. The end-of-session pass fixes this.
- **The pyannote file pipeline was slow and worse.** About 6 min per run on this meeting, with too many speakers
  at the default threshold, so we don't use it.
  Files use the same pipeline as the end of a live session.
- **Speed:** embeddings for the whole 17.5 min meeting take 35 s with CAM++ (RTF 0.03) and 69 s with WeSpeaker.
  Clustering takes milliseconds.

Full sweep (two models, two window sizes, four thresholds): run the benchmark;
`target/bench/diarization.md` holds the last output.

## Decisions (2026-12-10)

The owner chose CAM++, approved the quality gate below, and chose provisional grey "Speaker ?" labels for live voices with under ~10 s of speech.

## Recommendation

- **Embedding model: 3D-Speaker CAM++ (VoxCeleb).**
  Same accuracy as WeSpeaker, twice as fast, and Apache-2.0, so no attribution licence.
  WeSpeaker is CC-BY-4.0.
- **Settings:** 3 s windows every 1.5 s. Live threshold 0.3, end of session 0.4.
  Cleanup minimum is 10 s of speech per speaker.
- **Proposed quality gate on AMI ES2004a:**
  - speaker confusion ≤ 5 % after the session and ≤ 8 % live;
  - speaker count within ±1 after the session;
  - total DER ≤ 30 % (the floor from overlapping speech is 14.7 %).
- **Not in v1:** splitting overlapping speech between two speakers. It would need pyannote's overlap detection,
  which was slow here; parked in `deferred.md` if wanted.

## Licences

- Silero VAD: MIT.
- pyannote segmentation-3.0: MIT. Not used in the recommended pipeline.
- 3D-Speaker CAM++: Apache-2.0.
- WeSpeaker ResNet34-LM: CC-BY-4.0. If chosen, credit it in About/NOTICE.
- **Avoid sherpa's "reverb" diarization models:** their licence forbids production use, even free.
