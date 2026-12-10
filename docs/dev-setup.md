# Development setup

Everything a fresh machine or a new macOS user account needs. Per-user items live
outside the repo and must be set up again for each account.

## Tools

1. **Rust** (stable) via rustup: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`
2. **CMake** (whisper.cpp builds with it). If Homebrew works for your user: `brew install cmake`.
   Otherwise a user-local copy works:
   `python3 -m venv ~/.local/nalialia-tools && ~/.local/nalialia-tools/bin/pip install cmake`,
   then add `~/.local/nalialia-tools/bin` to `PATH`.
3. **Node.js** and **pnpm** for the UI (`ui/`).
4. **gh** (GitHub CLI), logged in with an account that has write access to the repo.

## Data (gitignored, re-downloadable)

- `scripts/fetch_models.sh`: all models into `models/` (about 2.5 GB).
- `python3 -I scripts/fetch_testdata.py`: FLEURS test clips and the mixed-language clip into `testdata/`.
- AMI diarization test meeting:
  ```
  mkdir -p testdata/ami
  curl -fL -o testdata/ami/ES2004a.wav https://groups.inf.ed.ac.uk/ami/AMICorpusMirror/amicorpus/ES2004a/audio/ES2004a.Mix-Headset.wav
  curl -fL -o testdata/ami/ES2004a.rttm https://raw.githubusercontent.com/pyannote/AMI-diarization-setup/main/only_words/rttms/test/ES2004a.rttm
  ```

## Checks before pushing

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
(cd ui && pnpm install && pnpm build)
```

## Release signing key (macOS): keep it safe

- The release identity is **"nalialia Code Signing"**, SHA-1 `FD6F1A7FB4814B6BF34BDC9A9CD3DEA88D4E5541`, valid until 2036.
- It was created in `~/.nalialia-signing/` of the account that started the project:
  - `nalialia-signing.p12` with its password in `p12-password.txt`;
  - `signing.keychain-db` with its password in `keychain-password.txt`.
- **It is not in the repo and must never be.** Store the `.p12` and its password in a password manager.
- CI will get them as GitHub secrets.
- Losing it means every user has to grant the macOS microphone and system-audio permissions again after the next update.

## macOS permissions

Microphone and System Audio Recording permissions are per user and per app.
A new account grants them again on first run.
