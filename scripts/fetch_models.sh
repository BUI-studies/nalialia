#!/usr/bin/env bash
# Downloads every model used in development and benchmarks into models/
# (gitignored). About 2.5 GB. Safe to re-run: existing files are skipped.
#
#   scripts/fetch_models.sh
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p models && cd models

get() { # url [output]
  local out="${2:-$(basename "$1")}"
  if [[ -e "$out" ]]; then echo "have $out"; return; fi
  echo "get  $out"; curl -fL --retry 3 -o "$out.part" "$1" && mv "$out.part" "$out"
}
unpack() { # url dir
  if [[ -d "$2" ]]; then echo "have $2"; return; fi
  echo "get  $2"; curl -fL --retry 3 "$1" | tar -xj
}

W=https://huggingface.co/ggerganov/whisper.cpp/resolve/main
S=https://github.com/k2-fsa/sherpa-onnx/releases/download

# Speech-to-text (chosen engine: whisper.cpp; tiers small / turbo / large-v3)
get "$W/ggml-small-q5_1.bin"
get "$W/ggml-large-v3-turbo-q5_0.bin"
get "$W/ggml-large-v3-q5_0.bin"
# Voice activity detection
get "$S/asr-models/silero_vad.onnx"
# Speaker embeddings (chosen: 3D-Speaker CAM++; WeSpeaker kept for the benchmark)
get "$S/speaker-recongition-models/3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx"
get "$S/speaker-recongition-models/wespeaker_en_voxceleb_resnet34_LM.onnx"
# Benchmark-only models
unpack "$S/speaker-segmentation-models/sherpa-onnx-pyannote-segmentation-3-0.tar.bz2" sherpa-onnx-pyannote-segmentation-3-0
unpack "$S/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2" sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8
echo "done"
