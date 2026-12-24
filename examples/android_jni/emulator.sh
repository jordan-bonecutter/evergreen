#!/usr/bin/env bash
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
APP=$here exec bash "$here/../android/emulator.sh" "$@"
