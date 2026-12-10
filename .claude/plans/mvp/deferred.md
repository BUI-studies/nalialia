# Deferred: nalialia v1, desktop meeting transcriber

Everything put off from this task, grouped by the stage where it should be picked up. This file is the only place deferred items are written; `prompt.md` and `status.md` point here.

Rules for whoever writes here (plan-prompt, plan mode, or a development agent):
- Name each stage by its theme, for example "Payments go-live" or "Admin polish", never by a number. Put a new item into the stage it fits; if none fits, add a new named stage.
- One entry per item, in the format below. Do not delete entries; mark them resolved.
- Order stages by when they should run, earliest first, and say in one line under each heading why the items belong together.

## Repository settings
Admin-only GitHub settings that need the org owner; nothing in the code depends on them.

### Branch protection and merge types
- Type: task
- Deferred by: main session, on 2026-12-10
- Reason: the account has Write, not Admin, on BUI-studies/nalialia, so the API refuses repo settings.
- Blocks: enforcing squash into `dev` and merge commits into `main`
- Status: resolved (owner set rulesets on main and dev on 2026-12-10: deletion, non-fast-forward, pull request)

## Phones and web reach
Getting nalialia onto iOS and Android (and browsers) after the desktop app works, reusing its core.

### PWA for phones
- Type: task
- Deferred by: Q&A, on 2026-12-10
- Reason: the user chose desktop first. On iOS (no paid account) the only free route is a PWA. Phones can do mic and file import only, because no phone OS lets an app capture other apps' call audio.
- Blocks: nothing in v1
- Status: open

### Alternative host-app routes (Obsidian plugin, browser extension, Android APK)
- Type: question
- Deferred by: Q&A, on 2026-12-10
- Reason: research showed an Obsidian plugin reaches all 5 platforms through one install, and a browser extension gives one-click tab capture for browser meetings. The user wants "creative" reach without shipping signed apps; revisit once desktop v1 ships.
- Blocks: nothing in v1
- Status: open

## Transcript quality
Accuracy work after v1 is usable end to end.

### Splitting overlapping speech between speakers
- Type: task
- Deferred by: main session, on 2026-12-10
- Reason: one speaker per moment can't score below 14.7% DER on AMI ES2004a. Fixing it needs overlap detection (pyannote segmentation), which was slow (about 6 min per 17-minute meeting) in step 4.
- Blocks: nothing in v1
- Status: open

### Diarization check on Ukrainian and ruzzian speakers
- Type: task
- Deferred by: main session, on 2026-12-10
- Reason: no freely licensed Ukrainian multi-speaker set with speaker labels was found; AMI is English. Verify on real recordings from the user.
- Blocks: nothing in v1
- Status: open

## Distribution polish
Smoothing installation once v1 has public releases.

### Windows hand test of live capture
- Type: task
- Deferred by: main session, on 2026-12-10
- Reason: no Windows machine available during the stream; the user decided to treat Windows capture (WASAPI loopback) as working. It compiles and CI builds `record.exe`.
- Blocks: the first public release (must pass before tagging v1)
- Status: open

### Windows signing through SignPath
- Type: task
- Deferred by: plan mode, on 2026-12-10
- Reason: SignPath Foundation requires an already-released, maintained project with reputation; first Windows builds ship unsigned.
- Blocks: Smart App Control-friendly Windows installs
- Status: open

### Homebrew distribution
- Type: question
- Deferred by: plan mode, on 2026-12-10
- Reason: Homebrew disables casks that fail Gatekeeper (non-notarized) from September 2026; a self-hosted tap is the only route and is unverified.
- Blocks: nothing
- Status: open
