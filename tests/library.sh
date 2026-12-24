#!/usr/bin/env bash
set -e
set -o pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
EVG=${EVG:-build/stage2}
WIDE='/std/jpeg/(colour32|packing|ycc32)\.evg$'
LINUX='/std/(net|async|http)/|/std/mapped_memory\.evg$'
library() {
	{
		find "$PWD/core" "$PWD/std" "$PWD/platforms/$2" -name '*.evg'
		find "$PWD/machines/${1%%/*}" -maxdepth 1 -name '*.evg'
		find "$PWD/machines/$1" -maxdepth 1 -name '*.evg'
	} | sort -u | grep -Ev "$3" | xargs "$EVG" --library --root "$PWD" --machine "$1" --platform "$2"
}
library x86_64 x86_64-linux "/std/ui/|$WIDE"
library x86_64/v3 x86_64-linux "/std/ui/"
library wasm32 wasm32-wasi "/std/ui/|$LINUX|$WIDE"
library wasm32 wasm32-web "/std/(env|fs)\.evg$|$LINUX|$WIDE"
echo "the library is verified"
