# nalialia: notes for Claude sessions

Local-first meeting transcriber: live (system audio + mic) or audio/video files
→ one timecoded transcript with renamable speakers. Free, open source (MIT), and all
data stays on the user's device.

## Where things are

- **Plan and decisions:** `.claude/plans/mvp/`
  - `prompt.md` has the settled decisions; don't reopen them.
  - `approved-plan.md` lists the steps.
  - `status.md` holds task state; keep it updated.
  - `deferred.md` holds parked items.
  - `da-log.md` records devil's advocate verdicts; dismissed points are settled.
- **Research and benchmark results:** `docs/` (`engine-comparison.md`, `diarization.md`,
  `spikes/capture-and-signing.md`, `dev-setup.md`).
- **Code:**
  - `crates/capture`: mic and system audio.
  - `crates/stt`: whisper.cpp; Parakeet is benchmark-only.
  - `crates/diarize`: VAD, embeddings and clustering.
  - `crates/store`: SQLite, search and crash safety.
  - `ui/`: Svelte 5 frontend.
  - `src-tauri/`: Tauri v2 shell (next).

## Rules

- Talk to the owner in **Ukrainian** unless asked otherwise.
- Call the russian language **"ruzzian"** in chat, specs and code comments. In the Ukrainian UI it is "свино-собача".
  Interface languages are Ukrainian and English only; ruzzian is allowed only as a speech language.
- **Git flow:** `feat/*` → `dev` (squash) → `main` (merge commit) → automated release (release-please, Conventional Commits).
  - Open PRs into `dev`. **Never merge PRs; the owner merges by hand.** The PR title must be a Conventional Commit.
  - The repo belongs to a personal GitHub account, so collaborators have Write, not Admin, and can't change repo settings.
    Give the owner click-by-click steps instead.
- **Push once per logical change.** Run the checks in `docs/dev-setup.md` locally first.
  Each push cancels the running CI.
- **Windows linking:** every crate that depends on `sherpa-onnx` must use
  `[target.'cfg(not(windows))'.dependencies] sherpa-onnx = "2.0"` and
  `[target.'cfg(windows)'.dependencies] sherpa-onnx = { version = "2.0", default-features = false, features = ["shared"] }`.
  Static sherpa (/MT) can't link with whisper.cpp (/MD). CI enforces this.
- **Privacy:**
  - Voice embeddings are never stored.
  - No network except the model download, the update check and opted-in cloud STT.
  - Never commit secrets; the macOS signing key stays outside the repo (see `docs/dev-setup.md`).
- Don't switch branches while a long benchmark runs from `target/`; use a git worktree.
