#!/usr/bin/env bash
# Runs a model through `std::ml` against a reference run of it by another runtime.
# usage: tests/ml_files/reference.sh <compiler> <directory> [compiler flags...]
# The directory holds dpdfnet4.onnx (inputs `spec` [1,1,161,2] and `state_in` [52592], outputs
# `spec_e` and `state_out`) and, as little-endian f32: spec.f32 and spec_e.f32, the input and the
# output of each frame in turn; state0.f32, the state before the first frame; and
# state_after_1_2_10_100_300.f32, the state after those frames. None of them is in the
# repository: the model is 11 MB. The files are copied beside this script, where the compiler
# reads the model, and are ignored by git there.
set -eu
cd "$(dirname "$0")/../.."
compiler=$1
from=$2
shift 2
cp "$from"/dpdfnet4.onnx "$from"/spec.f32 "$from"/spec_e.f32 "$from"/state0.f32 \
	"$from"/state_after_1_2_10_100_300.f32 tests/ml_files/reference/
mkdir -p build/tests
"$compiler" tests/ml_files/reference.evg "$@" -o build/tests/ml_reference
case " $* " in
*" aarch64 "*) qemu-aarch64 build/tests/ml_reference ;;
*) build/tests/ml_reference ;;
esac
