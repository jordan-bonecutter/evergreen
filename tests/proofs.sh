#!/usr/bin/env bash
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.."
out=build/proofs
rm -rf "$out"
mkdir -p "$out"
cp "${EVG:-build/stage2}" "$out/fresh"
cp "${EVG:-build/stage2}" "$out/shared"
fresh() {
	"$out/fresh" --root . "$@"
}
shared() {
	"$out/shared" --root . "$@"
}
failed=0
for source in tests/*.evg; do
	name=$(basename "$source" .evg)
	rm -f "$out/fresh.proofs"
	fresh "$source" -o "$out/cold"
	fresh "$source" -o "$out/warm"
	shared "$source" -o "$out/mixed"
	if ! cmp -s "$out/cold" "$out/warm" || ! cmp -s "$out/cold" "$out/mixed"; then
		echo "FAIL proofs/$name: a remembered proof changed the output"
		failed=1
	fi
done
for source in tests/reject/*.evg; do
	name=$(basename "$source" .evg)
	if ! shared "$source" -o "$out/refused" 2>&1 | cmp -s - "tests/reject/$name.err"; then
		echo "FAIL proofs/reject/$name: wrong error with remembered proofs"
		failed=1
	fi
done
for case in tests/proofs/*/; do
	name=$(basename "$case")
	rm -f "$out/fresh.proofs"
	cp "$case/a.evg" "$out/case.evg"
	if ! fresh "$out/case.evg" -o "$out/case" || [ "$("$out/case")" != ok ]; then
		echo "FAIL proofs/$name: the first program is refused"
		failed=1
	fi
	cp "$case/b.evg" "$out/case.evg"
	if fresh "$out/case.evg" -o "$out/case" > "$out/warm.err" 2>&1; then
		echo "FAIL proofs/$name: a stale proof accepted the changed program"
		failed=1
	fi
	rm -f "$out/fresh.proofs"
	fresh "$out/case.evg" -o "$out/case" > "$out/cold.err" 2>&1
	if ! cmp -s "$out/warm.err" "$out/cold.err"; then
		echo "FAIL proofs/$name: a remembered proof changed the error"
		failed=1
	fi
done
rm -f "$out/fresh.proofs"
fresh examples/hello.evg -o "$out/cold"
for damage in empty short noise flipped; do
	rm -f "$out/fresh.proofs"
	fresh examples/hello.evg -o "$out/warm"
	case $damage in
	empty) : > "$out/fresh.proofs" ;;
	short) head -c 100 "$out/fresh.proofs" > "$out/cut" && mv "$out/cut" "$out/fresh.proofs" ;;
	noise) head -c 4128 /dev/urandom > "$out/fresh.proofs" ;;
	flipped) printf '\377' | dd of="$out/fresh.proofs" bs=1 seek=1000 conv=notrunc status=none ;;
	esac
	fresh examples/hello.evg -o "$out/damaged"
	fresh examples/hello.evg -o "$out/warm"
	if ! cmp -s "$out/cold" "$out/damaged" || ! cmp -s "$out/cold" "$out/warm"; then
		echo "FAIL proofs/$damage: a damaged file changed the output"
		failed=1
	fi
done
fresh examples/hello.evg --machine wasm32 --platform wasm32-wasi -o "$out/warm"
rm -f "$out/fresh.proofs"
fresh examples/hello.evg --machine wasm32 --platform wasm32-wasi -o "$out/cold"
if ! cmp -s "$out/cold" "$out/warm"; then
	echo "FAIL proofs/machine: another machine's proofs changed the output"
	failed=1
fi
mkdir "$out/root"
cp -r core std machines platforms "$out/root"
rm -f "$out/fresh.proofs"
if ! "$out/fresh" --root "$out/root" tests/proofs/op.evg -o "$out/case" || [ "$("$out/case")" != ok ]; then
	echo "FAIL proofs/op: the program is refused"
	failed=1
fi
sed -i 's/=> result == self + other by {trustme}/=> result >= self by {trustme}/' "$out/root/machines/x86_64/unsigned.evg"
if cmp -s machines/x86_64/unsigned.evg "$out/root/machines/x86_64/unsigned.evg" || "$out/fresh" --root "$out/root" tests/proofs/op.evg -o "$out/case" > "$out/warm.err" 2>&1; then
	echo "FAIL proofs/op: a stale proof outlived what a machine operation ensures"
	failed=1
fi
rm -f "$out/fresh.proofs"
"$out/fresh" --root "$out/root" tests/proofs/op.evg -o "$out/case" > "$out/cold.err" 2>&1
if ! cmp -s "$out/warm.err" "$out/cold.err"; then
	echo "FAIL proofs/op: a remembered proof changed the error"
	failed=1
fi
rm -f "$out/fresh.proofs"
fresh examples/hello.evg -o "$out/cold"
head -c 24 "$out/fresh.proofs" > "$out/before"
printf x >> "$out/fresh"
fresh examples/hello.evg -o "$out/warm"
head -c 24 "$out/fresh.proofs" > "$out/after"
if cmp -s "$out/before" "$out/after" || ! cmp -s "$out/cold" "$out/warm"; then
	echo "FAIL proofs/compiler: another compiler trusted this one's proofs"
	failed=1
fi
[ "$failed" = 0 ] && echo "proof tests pass"
exit "$failed"
