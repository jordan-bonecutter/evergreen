# Speech

`speech` listens to the microphone on Linux and writes what is said; `speech FILE.wav` writes
what is said in a file. The model is Moonshine tiny by Useful Sensors (27 million weights, MIT
licence on its model page), compiled into the program by `std::ml`: nothing is loaded when it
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

Build with `evg main.evg -o speech` from this directory. It takes about two minutes, most of
it laying the weights out for the kernels while the program is compiled.
