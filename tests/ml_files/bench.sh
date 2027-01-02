#!/usr/bin/env bash
# Builds the bench of `std::ml`, which times frames of noise through a speech model, for this
# machine and for Android on aarch64, and runs it here.
# usage: tests/ml_files/bench.sh <compiler> <directory> [frames]
# The directory holds dpdfnet4.onnx (11 MB, not in the repository; inputs `spec` and `state_in`,
# outputs `spec_e` and `state_out`). It is copied beside this script, where the compiler reads
# it, and is ignored by git there. The model is compiled into each program, so a program is all
# there is to carry to the machine that runs it.
#
# On a phone or a head unit, with the 1000 frames the bench runs when given no count:
#   adb push build/tests/ml_bench_aarch64 /data/local/tmp/ml_bench
#   adb shell chmod 755 /data/local/tmp/ml_bench
#   adb shell /data/local/tmp/ml_bench 1000
# To keep it on one core, find the fast cores (the highest numbers in
# `adb shell cat /sys/devices/system/cpu/cpu*/cpufreq/cpuinfo_max_freq`) and give one as a
# mask: `adb shell taskset 80 /data/local/tmp/ml_bench 1000` is core 7.
# The program times each frame with the clock and counts no instructions; where the device has
# simpleperf, it counts them:
#   adb shell simpleperf stat -e instructions,cpu-cycles,cache-misses /data/local/tmp/ml_bench 1000
# The counts are of the whole run, 1010 frames and the start.
set -eu
cd "$(dirname "$0")/../.."
compiler=$1
from=$2
frames=${3:-1000}
cp "$from"/dpdfnet4.onnx tests/ml_files/reference/
mkdir -p build/tests
"$compiler" tests/ml_files/bench.evg --root "$PWD" -o build/tests/ml_bench
"$compiler" tests/ml_files/bench.evg --root "$PWD" --machine aarch64 --platform android/aarch64 \
	-o build/tests/ml_bench_aarch64
echo "built build/tests/ml_bench and build/tests/ml_bench_aarch64"
build/tests/ml_bench "$frames"
