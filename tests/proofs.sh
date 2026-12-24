#!/usr/bin/env bash
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.."
compiler=${EVG:-build/stage2}
out=build/proofs
rm -rf "$out"
mkdir -p "$out"
failed=0
for source in tests/*.evg; do
	name=$(basename "$source" .evg)
	"$compiler" "$source" --no-proofs -o "$out/$name.off"
	"$compiler" "$source" --proofs "$out/$name.proofs" -o "$out/$name.cold"
	"$compiler" "$source" --proofs "$out/$name.proofs" -o "$out/$name.warm"
	"$compiler" "$source" --proofs "$out/all.proofs" -o "$out/$name.shared"
	if ! cmp -s "$out/$name.off" "$out/$name.cold" || ! cmp -s "$out/$name.off" "$out/$name.warm" || ! cmp -s "$out/$name.off" "$out/$name.shared"; then
		echo "FAIL proofs/$name: the cache changed the output"
		failed=1
	fi
	rm -f "$out/$name.off" "$out/$name.cold" "$out/$name.warm" "$out/$name.shared" "$out/$name.proofs"
done
for source in tests/reject/*.evg; do
	name=$(basename "$source" .evg)
	if ! "$compiler" "$source" --proofs "$out/all.proofs" -o "$out/$name" 2>&1 | cmp -s - "tests/reject/$name.err"; then
		echo "FAIL proofs/reject/$name: wrong error with a warm cache"
		failed=1
	fi
done
for case in tests/proofs/*/; do
	name=$(basename "$case")
	cp "$case/a.evg" "$out/case.evg"
	if ! "$compiler" "$out/case.evg" --proofs "$out/$name.proofs" -o "$out/case" || [ "$("$out/case")" != ok ]; then
		echo "FAIL proofs/$name: the first program is refused"
		failed=1
	fi
	cp "$case/b.evg" "$out/case.evg"
	if "$compiler" "$out/case.evg" --proofs "$out/$name.proofs" -o "$out/case" > "$out/warm.err" 2>&1; then
		echo "FAIL proofs/$name: a stale proof accepted the changed program"
		failed=1
	fi
	"$compiler" "$out/case.evg" --no-proofs -o "$out/case" > "$out/off.err" 2>&1
	if ! cmp -s "$out/warm.err" "$out/off.err"; then
		echo "FAIL proofs/$name: the cache changed the error"
		failed=1
	fi
done
for damage in empty short noise flipped; do
	"$compiler" examples/hello.evg --proofs "$out/damaged.proofs" -o "$out/hello.cold"
	case $damage in
	empty) : > "$out/damaged.proofs" ;;
	short) head -c 100 "$out/damaged.proofs" > "$out/cut" && mv "$out/cut" "$out/damaged.proofs" ;;
	noise) head -c 4144 /dev/urandom > "$out/damaged.proofs" ;;
	flipped) printf '\377' | dd of="$out/damaged.proofs" bs=1 seek=1000 conv=notrunc status=none ;;
	esac
	"$compiler" examples/hello.evg --proofs "$out/damaged.proofs" -o "$out/hello.damaged"
	"$compiler" examples/hello.evg --proofs "$out/damaged.proofs" -o "$out/hello.warm"
	if ! cmp -s "$out/hello.cold" "$out/hello.damaged" || ! cmp -s "$out/hello.cold" "$out/hello.warm"; then
		echo "FAIL proofs/$damage: a damaged cache changed the output"
		failed=1
	fi
	rm -f "$out/damaged.proofs"
done
"$compiler" examples/hello.evg --proofs "$out/machines.proofs" -o "$out/hello"
"$compiler" examples/hello.evg --machine wasm32 --platform wasm32-wasi --proofs "$out/machines.proofs" -o "$out/hello.warm"
"$compiler" examples/hello.evg --machine wasm32 --platform wasm32-wasi --no-proofs -o "$out/hello.off"
if ! cmp -s "$out/hello.off" "$out/hello.warm"; then
	echo "FAIL proofs/machine: another machine's proofs changed the output"
	failed=1
fi
[ "$failed" = 0 ] && echo "proof cache tests pass"
exit "$failed"
