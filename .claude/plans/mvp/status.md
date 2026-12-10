# Status: nalialia v1, desktop meeting transcriber

Last updated: 2026-12-10 21:00 by main session

Mirror of Claude Code's task list for this work. Update a row whenever a task changes state.

## Tasks

| # | Task | State | Owner | Notes |
|---|---|---|---|---|
| 1 | Bootstrap repo (main/dev, LICENSE, README, configs) | done | main session | pushed; branch protection parked, see deferred.md |
| 2 | Spike: audio capture + macOS self-signing | done | main session | macOS go (docs/spikes/capture-and-signing.md); Windows assumed working by user decision, hand test parked, see deferred.md |
| 3 | Spike: STT + engine comparison table | done | main session | user chose whisper.cpp (docs/engine-comparison.md); PR #2 |
| 4 | Diarization (live + re-clustering) | done | main session | CAM++, gate approved (docs/diarization.md); PR #3 |
| 5 | Storage (SQLite, FTS, crash recovery) | done | main session | PR #4 |
| 6 | UI | in progress | main session | walking skeleton: ui/ window done; next src-tauri shell + live pipeline; draft PR feat/app-skeleton |
| 7 | Cloud STT (Soniox, Deepgram) | pending | | |
| 8 | Updater | pending | | |
| 9 | CI/CD + release | pending | | |
| 10 | Docs (Open Anyway, signing policy) | pending | | |
| 11 | Capture: survive device/sample-rate changes mid-session | pending | | found in spike test 4 |

States: pending, in progress, done, parked.

A parked task gets its full entry in `deferred.md` (reason, what it blocks, who and when, stage); its row here only says "see deferred.md".
