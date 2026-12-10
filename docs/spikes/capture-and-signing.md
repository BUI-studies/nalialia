# Spike: live audio capture and macOS self-signing

Date: 2026-12-10. Machine: MacBook Pro, Apple Silicon, macOS 27.2, Bluetooth headset.
Code: `crates/capture`, `crates/capture/examples/record.rs`, `scripts/spike-macos-app.sh`, `scripts/spike-run.sh`.

## Verdict

**Go.** On macOS, a self-signed, non-notarized app can capture the microphone and the system
audio of other apps, and it keeps both permissions across updates as long as every release
is signed with the same certificate.

## Results

| # | Test | Result |
|---|---|---|
| 1 | `record` from Terminal: mic (cpal) + system (Core Audio process tap) | Both tracks carry audio. First run exposed a bug: the tap format said 48 kHz while the aggregate device ran at 16 kHz (headset in call mode), so the system track played 3x fast. Fixed by reading the aggregate device's nominal sample rate. |
| 2 | Self-signed `nalialia-spike.app` 0.0.1, quarantined (as if downloaded) | Gatekeeper: "Apple could not verify … is free of malware" with Done / Move to Bin. Opened with System Settings → Privacy & Security → Open Anyway. macOS then asked for the microphone and System Audio Recording permissions **in the app's name**. Both tracks recorded. |
| 3 | Update 0.0.2: new cdhash, same certificate, no quarantine (as the Tauri updater installs it) | **No permission prompts, no Gatekeeper.** Both tracks recorded. |
| 4 | Control 0.0.3: ad-hoc signature (`codesign -s -`) | macOS **asked for both permissions again**. |

Why: the designated requirement of a certificate-signed build is
`identifier "app.nalialia.spike" and certificate root = H"<cert sha1>"`. It stays the same
across releases. An ad-hoc build's requirement is `cdhash H"…"`, which changes with every build.

## Facts for the build pipeline

- `codesign` signs with the self-signed identity even though `security find-identity` marks it
  `CSSMERR_TP_NOT_TRUSTED`. No trust settings or admin rights are needed, so CI can sign headlessly
  from a temporary keychain.
- Hardened runtime (`--options runtime`) works with the entitlement
  `com.apple.security.device.audio-input`.
- `Info.plist` needs `NSMicrophoneUsageDescription` and `NSAudioCaptureUsageDescription`.
- Appending bytes to a signed Mach-O breaks strict validation. Version differences belong in
  resources or in the build itself.
- The release identity is "nalialia Code Signing" (SHA-1 `FD6F1A7FB4814B6BF34BDC9A9CD3DEA88D4E5541`,
  valid until 2036-12-07). Its `.p12` and password are kept off-repo by the maintainer and go into
  GitHub secrets for CI. **Losing that key means every user re-grants permissions after the next update.**

## Open issues found

- **Device or rate change mid-session.** In test 4 the microphone reported 16 kHz but delivered
  about 20.4 kHz on average (19.2 s of samples in 15.1 s), most likely because the input changed
  while the permission prompt was up. The core must detect device and format changes, restart the
  stream, and derive timecodes from the clock rather than from sample counts alone.
- **Windows and Linux are not tested on hardware yet.** Windows compiles (`cargo check --target
  x86_64-pc-windows-msvc`). Linux needs ALSA and PulseAudio headers, so CI on Ubuntu checks it.
  The user tests Windows by hand with the CI-built `record.exe`.
