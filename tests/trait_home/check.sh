#!/usr/bin/env bash
# inputs: tests/trait_home/**
set -eu
set -o pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
out=$root/build/trait_home
rm -rf "$out"
mkdir -p "$out"
cp -r "$here/seen.evg" "$here/unseen.evg" "$here/kinds" "$here/clash" "$out"
cd "$out"
"$compiler" seen.evg --root "$root" --check -o seen
[ "$(./seen)" = "30 40 40" ]
unseen=$("$compiler" unseen.evg --root "$root" -o unseen 2>&1 || true)
[ "$unseen" = 'unseen.evg:4:37: `describe` comes from `impl Describe for usize` in kinds/describe.evg, the trait'"'"'s file, and such a method is called where its trait is in sight: `use` the trait or its module here' ]
cd clash
clash=$("$compiler" main.evg --root "$root" -o clash 2>&1 || true)
[ "$clash" = 'describe.evg:8:6: an `impl` in point.evg already gives `Describe` to `Point`; a type has one `impl` of a trait, in the type'"'"'s file or in the trait'"'"'s' ]
echo "trait_home ok: an impl in the trait's file is found where the trait is in sight, and one in each home is refused"
