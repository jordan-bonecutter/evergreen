#!/usr/bin/env bash
# inputs: examples/speech/** std/ml/** std/audio/pulse/**
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
for file in encoder_model.onnx decoder_model_merged.onnx tokenizer.json beckett.wav; do
	if [ ! -f "$here/model/$file" ]; then
		echo "speech skipped: model/$file is not here; README.md says where the four files come from"
		exit 0
	fi
done
(cd "$here/model" && sha256sum --quiet -c "$here/model.sha256")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$here"
"$compiler" main.evg --root "$root" ${CHECK:+--check} -o "$work/speech"
"$work/speech" model/beckett.wav | cmp - "$here/check.out" || { "$work/speech" model/beckett.wav; exit 1; }
"$work/speech" rehearse model/beckett.wav | cmp - "$here/rehearse.out" || { "$work/speech" rehearse model/beckett.wav | tr '\r' '\n'; exit 1; }
echo "speech ok: ten seconds of speech transcribed token for token as onnxruntime transcribes them, and found and shown as it is said when heard a tenth of a second at a time over a hiss"
