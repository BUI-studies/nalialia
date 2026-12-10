# Devil's advocate log
Task: nalialia v1, a local-first desktop meeting transcriber.

### Optional cloud speech-to-text in v1
- Source: Q&A
- Answer: local by default plus optional cloud
- Pushback: cloud adds settings, network code and a privacy warning, and breaks the simple "100% on device" promise; free tiers change. Alternative: local only in v1, cloud later.
- Verdict: dismiss
- Result: optional bring-your-own-key cloud stays in v1, off by default.

### App shape: desktop first or PWA first
- Source: Q&A (subagent)
- Answer: own unsigned Tauri desktop app first, PWA for phones later
- Pushback: non-technical users hit Gatekeeper and Smart App Control first and many quit; a PWA reaches all 5 platforms from day one and forces a reusable WASM core. Alternative: PWA v1 plus a small system-audio helper in v2.
- Verdict: dismiss
- Result: desktop app first. Windows signing via SignPath and a PWA-reusable core are added as constraints.

### Model size selection
- Source: Q&A
- Answer: user picks the model size on first run
- Pushback: "Small vs Large" means nothing to non-technical users. Alternative: auto-pick by hardware, with an override in Settings.
- Verdict: adopt (modified)
- Result: the app recommends a size based on hardware, shows the pros and cons of each option, and the user picks.

### Keep live audio or text only
- Source: Q&A
- Answer: text only
- Pushback: without audio, users can't re-listen to verify edits, and there is no more accurate post-meeting speaker separation. Alternative: temporary audio with a delete button, auto-delete, and a text-only setting.
- Verdict: worth considering
- Result: text only stands; plan mode may propose an optional temporary-audio feature for approval.

### macOS signing: unsigned or self-signed
- Source: Q&A (follow-up)
- Answer: switch from unsigned to self-signed, to avoid being blocked
- Pushback: self-signing does not satisfy Gatekeeper; only a paid Developer ID with notarization removes the "Open Anyway" step. Its real benefits are that Apple Silicon requires some signature, and a stable identity keeps OS permissions across updates.
- Verdict: adopt
- Result: self-signed certificate in CI, not notarized; the one-time "Open Anyway" stays documented.

### STT engine: whisper.cpp or sherpa-onnx
- Source: plan mode
- Answer: whisper.cpp
- Pushback: sherpa-onnx as a single runtime (VAD, STT with Parakeet-v3, diarization) with ready WASM; likely lower Ukrainian WER.
- Verdict: worth considering (user wants real data)
- Result: step 3 benchmarks both on FLEURS and writes `docs/engine-comparison.md`; the user picks the engine from the table.
- Final (2026-12-10): after the benchmark the user chose whisper.cpp. Tiers: small q5_1 (English only or weak hardware, never with Ukrainian), large-v3-turbo q5_0 (recommended), large-v3 q5_0 (most accurate).

### Delete local model when a cloud key is connected
- Source: plan mode
- Answer: delete local model when cloud key is added
- Pushback: expired key, used-up credit or no internet leaves the app unusable until a 0.5–1.5 GB re-download.
- Verdict: adopt
- Result: the local model is disabled, not deleted; deletion is a separate button; on cloud failure the app offers switching back to local.

### Keeping voice embeddings for post-session re-clustering
- Source: plan mode
- Answer: store embeddings with the session
- Pushback: embeddings are biometric data on disk.
- Verdict: adopt
- Result: embeddings are deleted right after the end-of-session re-clustering.
