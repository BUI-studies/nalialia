## Goal
Build v1 of `nalialia`, a free, open-source desktop app (macOS, Windows, Linux). It turns a live meeting or an audio/video file into one timecoded transcript with renamable speakers. All user data stays on the user's device. The point is one-click meeting logging for non-technical people, with no accounts, no cost and no data leaving the machine unless they opt into cloud speech-to-text.

## Context
- Greenfield: the repo `nalialia` has no commits yet. The current local branch is `master`, but the main branch is meant to be `main`. There are no existing files, conventions, test or lint commands.
- Research done during the Q&A (2026-12-10), facts plan mode should re-verify:
  - macOS system audio needs macOS 13+ (ScreenCaptureKit) or 14.4+ (Core Audio taps), plus a one-time permission.
  - Windows has `WASAPI` loopback; Linux has a PipeWire/PulseAudio monitor source.
  - Unsigned macOS apps need "Open Anyway" in System Settings (the Control-click bypass is gone since Sequoia).
  - Windows 11 Smart App Control blocks unsigned apps, and SignPath offers free signing for open-source projects.
  - Small Whisper models handle Ukrainian and ruzzian poorly; larger ones (about 0.5–1.5 GB) are needed.

## Decisions
- Product form: a cross-platform desktop app built with Tauri, because the user wants a real app on every desktop without the web, and chose Tauri explicitly.
- Platforms in v1: macOS, Windows, Linux. Phones (iOS/Android) come later through a PWA, because iPhones can't run unsigned native apps and no phone can capture other apps' meeting audio. See `deferred.md`.
- Desktop-first over PWA-first was challenged and kept (see `da-log.md`), because full one-click capture of desktop meeting apps is the core value.
- No paid Apple developer account, ever: macOS builds are signed with a free self-signed certificate (not notarized), because the user considers the fee a ripoff and a stable signing identity lets macOS keep the mic and screen/system-audio permissions across app updates. With ad-hoc or no signing, each update can make macOS forget them and ask again. Gatekeeper still treats the app as from an unidentified developer, so a one-time "Open Anyway" step remains. Windows builds get free signing via SignPath for open source, because Smart App Control would otherwise block the non-technical audience.
- Open source, because it enables free Windows signing and lets users verify the privacy promise.
- Audience: the public, non-technical. Install, onboarding and every screen must make sense without technical knowledge, because strangers will download it.
- Data stays on the device only, in a local database inside the app, with export to files, because the user will not store any user data anywhere else.
- Live capture: computer sound (other participants) plus microphone (the user), with only the one-time OS permission, because it works with every meeting app, nobody joins the call, and it should be one click. The mic and system tracks can label the user's own lines for free.
- Inputs: live capture, audio files (mp3, m4a, wav, ogg) and video files (mp4, mov, mkv, webm). URLs such as YouTube are not supported, because the user chose only files and live capture.
- Speech-to-text runs locally by default (Whisper-family, free, offline), because it must be free and private.
- An optional cloud speech-to-text option stays in v1. The user brings their own key, and it is off by default. It stays because the user kept it after pushback (see `da-log.md`). Plan mode researches which service(s) to support (free tier or low cost, good Ukrainian, speaker separation) and asks for approval.
- Speech languages: Ukrainian, English and ruzzian, mixed within one meeting with automatic detection, because real meetings switch languages.
- Interface languages: Ukrainian and English only. Ruzzian never appears as an interface language, because the user forbids it.
- In speech-language lists, the language is labelled "свино-собача" (Ukrainian interface) or "ruzzian" (English interface). These labels are used because they are the user's own wording; a further label containing a slur was left out on purpose.
- Model choice: on first run the app recommends a model size based on the user's hardware and shows each option's pros and cons ("wins and losses"). The user picks, then the model downloads with a progress bar, and the app is fully offline after that. This is done because it keeps the installer small while explaining the trade-off in plain words.
- Onboarding asks which languages the user expects in recordings and meetings (Ukrainian, English, ruzzian; several allowed) before recommending a model, and the recommendation is based on language and hardware together, because accuracy differs a lot by language: in the step 3 benchmark Whisper small scored 23.9% WER on Ukrainian (fails the 15% gate) but 6.4% on English. So small is never recommended when Ukrainian is selected, and is fine for English only. The user can change their languages later in Settings. (Added by the user on 2026-12-10 during step 3.)
- Local engine: whisper.cpp, with model tiers small q5_1 / large-v3-turbo q5_0 (recommended) / large-v3 q5_0, because it was the most accurate on uk, ruzzian and en in the step 3 benchmark (`docs/engine-comparison.md`), labels each segment's language, and has a `WASM` build for the later PWA. Chosen by the user on 2026-12-10.
- Speakers: automatic generic labels ("Speaker 1", "Speaker 2"). A click renames a speaker everywhere, live and afterwards. The user can also reassign a single line to another speaker, because automatic separation makes mistakes.
- Diarization model: 3D-Speaker CAM++ (VoxCeleb) on 3 s windows every 1.5 s, live threshold 0.3, end-of-session threshold 0.4, with speakers under 10 s of speech folded into the nearest one, because it matched WeSpeaker's accuracy on AMI at twice the speed and is Apache-2.0 (`docs/diarization.md`). Chosen by the user on 2026-12-10.
- Diarization quality gate on AMI ES2004a: speaker confusion at most 5% after the session and at most 8% live, speaker count within one of the truth, total DER at most 30%, because overlapping speech alone sets a 14.7% floor and confusion is what a transcript reader notices. Approved by the user on 2026-12-10.
- Live speaker labels: a new voice shows as a grey provisional "Speaker ?" until it has about 10 s of speech, then gets a number or joins the closest speaker, because live clustering over-splits (10 speakers instead of 4 in the test) and a growing list of bogus speakers would confuse users. Chosen by the user on 2026-12-10.
- Transcript text is editable afterwards, and timecodes stay fixed, because users need to fix misheard words.
- Live view: the full app window by default, switchable to a compact always-on-top floating panel, because words should stay visible beside the meeting.
- Timecodes: time since the start of the meeting or file by default, changeable in Settings to clock time, because that matches recordings and video timelines.
- Live audio is not stored and only text is kept, because the user chose maximum privacy. Pushback here was rated "worth considering": plan mode may propose an optional temporary-audio feature for approval.
- Crash safety: the transcript is saved continuously, because everything up to a crash survives and the session reopens on restart.
- Export formats: Markdown/plain text, SRT/VTT subtitles and JSON (start and end times, speaker IDs, confidence). The user picks the format at export, because different users need different formats.
- Search across all saved meetings is in v1. AI summaries and action items are not, because the user kept v1 focused.
- Consent: when live capture starts, show a one-line reminder to get participants' consent, with a "don't show again" option, because recording people can be legally sensitive.
- Updates: the app checks GitHub Releases and asks "Update now". No user data is sent, because the user wants easy updates without breaking privacy.
- Name: `nalialia`, always lowercase, everywhere (window title, installers, repo), because the user prefers the modern look.
- Branching: `feat/*` → `dev` → `main`. A merge to `main` triggers an automated release that builds installers for all 3 OSes and attaches them to a GitHub Release, because the user set this git flow.
- Merge types (delegated to Claude by the user): squash for `feat/*` → `dev` and a merge commit for `dev` → `main`, because features then stay one commit each and every release point is kept.
- Versioning: semantic versions (major.minor.patch), because the user asked for standard practice.
- Testing: automated tests use public, freely licensed speech samples in the 3 languages. The user tests live capture by hand on macOS and Windows, because those are the user's machines.

## Scope
In: the desktop app for 3 OSes; live and file transcription; speakers; editing; search; exports; first-run model setup; consent notice; update check; CI/CD release pipeline; repo setup with `main` and `dev`.
Out:
- Phones and PWA, which is a later stage (see `deferred.md`).
- AI summaries, which the user excluded.
- URL/YouTube input, which the user did not choose.
- A ruzzian interface, which the user forbids.
- Any server-side storage, which the user forbids.

## Constraints
- No Apple developer account or paid signing on macOS, because of the user's firm rule. Sign every macOS build in CI with the project's self-signed certificate, keeping the private key in CI secrets, because Apple Silicon refuses to run fully unsigned code and the permissions must survive updates. Document the "Open Anyway" steps in plain language with screenshots.
- No network traffic except the model download, the update check and opted-in cloud speech-to-text, because of the privacy promise.
- Build the transcription core so the later PWA can reuse it (for example a `WASM`-capable path), because phones are a planned next stage. This must not slow down v1 desktop quality.
- Everything must be free for the user, because that is a product rule.

## Success criteria
- CI builds installers for macOS, Windows and Linux on a merge to `main`, and a GitHub Release appears with the correct semantic version.
- The Windows installer is signed (SignPath) and Smart App Control does not block it.
- Automated tests transcribe the public samples in Ukrainian, English, ruzzian and a mixed clip. Each test passes a word-error-rate threshold that plan mode proposes and the user approves.
- On the user's macOS and Windows machines, one click during a real Zoom or Meet call shows words from both the remote participants and the user within a few seconds.
- Renaming "Speaker 2" updates every one of that speaker's lines; reassigning one line changes only that line.
- Killing the app mid-session and restarting it shows the transcript up to the kill.
- Each export (MD, SRT, VTT, JSON) opens correctly: SRT/VTT in a video player, JSON parses.
- A packet capture during a local-only session shows no outbound traffic except the update check.

## Investigate first
- Unverified research points:
  - Tauri plugins or crates for system audio on each OS, and whether self-signed, non-notarized macOS builds can obtain the audio-capture permission and keep it across updates.
  - Live diarization options that work offline (sherpa-onnx, pyannote, others).
  - Whisper variants (whisper.cpp, faster-whisper) for Ukrainian and ruzzian accuracy versus hardware.
  - The Tauri updater's own signing-key requirement.
  - SignPath eligibility rules.
- Choose the local database (for example SQLite with full-text search) for history, speakers and search.

## Questions for me
- Versioning: should version bumps be computed automatically from Conventional Commit messages (`feat:`, `fix:`) or set by hand before each merge to `main`? The release itself is automated either way.

## Execution
- Choose single-agent or multi-agent execution by task size, and say why in the plan. Multi-agent work is allowed; the Workflow tool runs only if I reply "use a workflow".
- Keep every task in Claude Code's task list (pending, in progress, done, parked) and mirror it to `status.md` next to this prompt as work moves.
- Deferred tasks and questions live only in `deferred.md` next to this prompt, grouped by the stage where they get picked up. Read it before planning and do not plan its open items into this stage.
- When a task is blocked by something nobody decided, add it to `deferred.md` in the matching named stage (or a new one) with reason, what it blocks, who and when, mark it parked in the task list, and keep going on the other tasks.
- Read `da-log.md` next to this prompt before planning; points I dismissed there are settled.

## How to work with me
- Do not assume anything. The Decisions section is settled; do not reopen it, and list anything you could not verify.
- Ask only about blockers the Q&A did not cover, with AskUserQuestion, before drafting the plan; every question offers "Defer to next stage". After that, park new gaps in `deferred.md` and keep going.
- Do not write or change files until I approve the plan, except appending your devil's advocate pass to `da-log.md`.

## Plan requirements
- Ordered, independently verifiable steps; each names the files it touches and how it is verified.
- Riskiest step first; call out risks, edge cases, test strategy and rollback where relevant.
- Before presenting, run a devil's advocate pass on your draft as described in `~/.claude/skills/plan-prompt/devils-advocate.md`, append it to `da-log.md`, get my verdict on each point, and fix what you adopt.
- Flag every decision that is mine. Be concise and do not restate this prompt.
