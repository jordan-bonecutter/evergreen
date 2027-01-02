# Speech

`speech` listens to the microphone on Linux and writes what is said; `speech FILE.wav` writes
what is said in a file. The model is Moonshine tiny by Useful Sensors (27 million weights, MIT
license on its model page), compiled into the program by `std::ml`: nothing is loaded when it
runs.

The model is not in this repository: it is 110 MB. Put these files in `model/` beside this
README, which git ignores, and `check.sh` checks them against `model.sha256`:

| File | Bytes | From |
| --- | --- | --- |
| `encoder_model.onnx` | 30882331 | https://huggingface.co/UsefulSensors/moonshine/resolve/main/onnx/merged/tiny/float/encoder_model.onnx |
| `decoder_model_merged.onnx` | 78227550 | https://huggingface.co/UsefulSensors/moonshine/resolve/main/onnx/merged/tiny/float/decoder_model_merged.onnx |
| `tokenizer.json` | 1985530 | https://huggingface.co/UsefulSensors/moonshine-tiny/resolve/main/tokenizer.json |
| `beckett.wav` | 318978 | https://raw.githubusercontent.com/usefulsensors/moonshine/main/language-bindings/python/src/moonshine_voice/assets/beckett.wav |

`beckett.wav` is the publisher's own ten-second test clip, which `check.sh` transcribes; the
microphone needs only the first three. Without the files `check.sh` says so and passes.

## Listening

The microphone is read a tenth of a second at a time, at 16 kHz. Speech starts when two
stretches in a row are louder than 1.6 times the room, and ends after a second and a half of
stretches that are not, or at ten seconds, which is as much as the model is compiled to hear at
once. While it lasts the transcript so far is written over its line every two seconds; when it
ends the line is settled and the next starts.

Loudness is measured after a filter that takes away what changes slowly, and the room's level
is the quietest stretch heard, let rise by a fiftieth a stretch while no one speaks. The
numbers are from a laptop's microphone: with nothing said its stretches measured 0.017 to
0.024 of full scale, and for most of a second after the sound card wakes it gives samples at
full scale below zero that drift back (`parec` records the same), which are not listened to.
`speech rehearse FILE.wav` feeds a file through the same listening with that waking and a hiss
of 0.02 added, which is how `check.sh` tests it without a microphone.

Build with `evg main.evg -o speech` from this directory. It takes a minute or two, most of
it laying the weights out for the kernels while the program is compiled. A transcript of ten
seconds takes under two seconds on one core; `--machine x86_64/v3` is faster where the
processor has AVX2.
