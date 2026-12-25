#!/usr/bin/env bash
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
ipa=$(bash "$here/ipa.sh" "$compiler")
python3 -I -m zipfile -l "$ipa" | awk 'NR > 1 { print $1 }' | sort | cmp - "$here/layout"
echo "ios ok: an unsigned .ipa holds Payload/Evergreen.app with its Info.plist and Mach-O"
