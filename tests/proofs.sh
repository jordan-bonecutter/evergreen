#!/usr/bin/env bash
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.."
source tests/cache.sh
out=build/proofs${EVG_TEST_SHARD:+-${EVG_TEST_SHARD%/*}}
mkdir -p "$out/cache"
find "$out" -mindepth 1 -maxdepth 1 ! -name cache -exec rm -rf {} +
rm -f "$out"/cache/fresh-*.proofs
export EVG_CACHE="$PWD/$out/cache"
cp "${EVG:-build/stage2}" "$out/fresh"
cp "${EVG:-build/stage2}" "$out/shared"
fresh() {
	EVG_CACHE_IDENTITY=fresh "$out/fresh" --root . "$@"
}
shared() {
	EVG_CACHE_IDENTITY=shared "$out/shared" --root . "$@"
}
remembered() {
	rm -f "$out"/cache/fresh-*.proofs "$out/cold" "$out/warm" "$out/mixed"
	fresh "tests/$1.evg" -o "$out/cold"
	fresh "tests/$1.evg" -o "$out/warm"
	shared "tests/$1.evg" -o "$out/mixed"
	if ! cmp -s "$out/cold" "$out/warm" || ! cmp -s "$out/cold" "$out/mixed"; then
		echo "FAIL proofs/$1: a remembered proof changed the output"
		return 1
	fi
}
refused() {
	if ! shared "tests/reject/$1.evg" -o "$out/refused" 2>&1 | cmp -s - "tests/reject/$1.err"; then
		echo "FAIL proofs/reject/$1: wrong error with remembered proofs"
		return 1
	fi
}
failed=0
for source in tests/*.evg; do
	name=$(basename "$source" .evg)
	cached "proofs/$name" -- remembered "$name" || failed=1
done
untouched=0
for source in tests/reject/*.evg; do
	name=$(basename "$source" .evg)
	if [ -n "${EVG_TEST_SINCE:-}" ] && [ build/tests/untouched/$name -nt "$EVG_TEST_SINCE" ]; then
		untouched=$((untouched + 1))
		continue
	fi
	cached "proofs/reject/$name" "file tests/reject/$name.err" -- refused "$name" || failed=1
done
echo "$untouched rejects opened no remembered proofs in tests/reject, so they are not refused again here"
cases() {
	local failed=0
	for case in tests/proofs/*/; do
		name=$(basename "$case")
		rm -f "$out"/cache/fresh-*.proofs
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
		rm -f "$out"/cache/fresh-*.proofs
		fresh "$out/case.evg" -o "$out/case" > "$out/cold.err" 2>&1
		if ! cmp -s "$out/warm.err" "$out/cold.err"; then
			echo "FAIL proofs/$name: a remembered proof changed the error"
			failed=1
		fi
	done
	rm -f "$out"/cache/fresh-*.proofs
	for part in first second first; do
		cp "tests/proofs/tied_instance_$part.evg" "$out/case.evg"
		if fresh "$out/case.evg" -o "$out/case" > "$out/warm.err" 2>&1; then
			echo "FAIL proofs/tied_instance: a false claim about a key was proven or remembered ($part)"
			failed=1
		fi
	done
	held() {
		od -An -t u8 -j 24 -N 8 "$out"/cache/fresh-*.proofs | tr -d ' '
	}
	for pair in order fn_props; do
		for first in first second; do
			second=$([ "$first" = first ] && echo second || echo first)
			rm -f "$out"/cache/fresh-*.proofs
			cp "tests/proofs/${pair}_$first.evg" "$out/case.evg"
			fresh "$out/case.evg" -o "$out/case" && "$out/case" > "$out/first.out"
			before=$(held)
			cp "tests/proofs/${pair}_$second.evg" "$out/case.evg"
			fresh "$out/case.evg" -o "$out/case" && "$out/case" > "$out/warm.out"
			after=$(held)
			rm -f "$out"/cache/fresh-*.proofs
			fresh "$out/case.evg" -o "$out/case" && "$out/case" > "$out/cold.out"
			if [ "$before" != "$after" ] || [ "$(held)" != "$before" ] || ! cmp -s "$out/first.out" "$out/warm.out" || ! cmp -s "$out/first.out" "$out/cold.out"; then
				echo "FAIL proofs/$pair: verifying the same routines in another order changed a key or an outcome ($before $after $(held))"
				failed=1
			fi
		done
	done
	rm -f "$out"/cache/fresh-*.proofs
	fresh examples/hello.evg -o "$out/cold"
	for damage in empty short noise flipped; do
		rm -f "$out"/cache/fresh-*.proofs
		fresh examples/hello.evg -o "$out/warm"
		pf=$(echo "$out"/cache/fresh-*.proofs)
		case $damage in
		empty) : > "$pf" ;;
		short) head -c 100 "$pf" > "$out/cut" && mv "$out/cut" "$pf" ;;
		noise) head -c 4128 /dev/urandom > "$pf" ;;
		flipped) printf '\377' | dd of="$pf" bs=1 seek=1000 conv=notrunc status=none ;;
		esac
		fresh examples/hello.evg -o "$out/damaged"
		fresh examples/hello.evg -o "$out/warm"
		if ! cmp -s "$out/cold" "$out/damaged" || ! cmp -s "$out/cold" "$out/warm"; then
			echo "FAIL proofs/$damage: a damaged file changed the output"
			failed=1
		fi
	done
	crowd() {
		local turn name
		for turn in 1 2 3; do
			for name in basics bufio str_wrong_length option_tag_forged slice_overstated; do
				if [ -f "tests/$name.evg" ]; then
					fresh "tests/$name.evg" --check -o "$out/crowd-$1-$name" > /dev/null 2>&1 &&
						"$out/crowd-$1-$name" | cmp -s - "tests/$name.out" || echo "$name"
				else
					fresh "tests/reject/$name.evg" -o "$out/crowd-$1-$name" 2>&1 |
						cmp -s - "tests/reject/$name.err" || echo "$name"
				fi
			done
		done > "$out/crowd-$1.wrong"
	}
	watch() {
		local size
		while [ ! -e "$out/crowd.done" ]; do
			for pf in "$out"/cache/fresh-*.proofs; do
				size=$(stat -c %s "$pf" 2> /dev/null) || continue
				if [ "$size" -lt 4128 ] || [ $(((size - 32) & (size - 33))) != 0 ]; then
					echo "$size"
				fi
			done
		done > "$out/crowd.torn"
	}
	rm -f "$out"/cache/fresh-* "$out/crowd.done"
	watch &
	watcher=$!
	crowds=()
	for each in 1 2 3 4 5 6 7 8; do
		crowd "$each" &
		crowds+=($!)
	done
	wait "${crowds[@]}"
	: > "$out/crowd.done"
	wait "$watcher"
	if [ -n "$(cat "$out"/crowd-*.wrong)" ] || [ -s "$out/crowd.torn" ] || [ -n "$(find "$out/cache" -name 'fresh-*.next')" ]; then
		echo "FAIL proofs/crowd: eight compilers sharing one proof file changed a verdict, showed a partial file or left one behind: $(cat "$out"/crowd-*.wrong | sort -u | tr '\n' ' ')$(head -3 "$out/crowd.torn" | tr '\n' ' ')"
		failed=1
	fi
	fresh examples/hello.evg --machine wasm32 --platform wasm32-wasi -o "$out/warm"
	rm -f "$out"/cache/fresh-*.proofs
	fresh examples/hello.evg --machine wasm32 --platform wasm32-wasi -o "$out/cold"
	if ! cmp -s "$out/cold" "$out/warm"; then
		echo "FAIL proofs/machine: another machine's proofs changed the output"
		failed=1
	fi
	library() {
		local name=$1 file=$2 change=$3 before=${4:-}
		rm -rf "$out/root"
		mkdir "$out/root"
		cp -r core std machines platforms "$out/root"
		sed -i "$before" "$out/root/$file"
		cp "$out/root/$file" "$out/stated"
		rm -f "$out"/cache/fresh-*.proofs
		if ! EVG_CACHE_IDENTITY=fresh "$out/fresh" --root "$out/root" "tests/proofs/$name.evg" -o "$out/case" || [ "$("$out/case")" != ok ]; then
			echo "FAIL proofs/$name: the program is refused"
			failed=1
		fi
		sed -i "$change" "$out/root/$file"
		if cmp -s "$out/stated" "$out/root/$file" || EVG_CACHE_IDENTITY=fresh "$out/fresh" --root "$out/root" "tests/proofs/$name.evg" -o "$out/case" > "$out/warm.err" 2>&1; then
			echo "FAIL proofs/$name: a stale proof outlived a change to $file"
			failed=1
		fi
		rm -f "$out"/cache/fresh-*.proofs
		EVG_CACHE_IDENTITY=fresh "$out/fresh" --root "$out/root" "tests/proofs/$name.evg" -o "$out/case" > "$out/cold.err" 2>&1
		if ! cmp -s "$out/warm.err" "$out/cold.err"; then
			echo "FAIL proofs/$name: a remembered proof changed the error"
			failed=1
		fi
	}
	library op machines/x86_64/unsigned.evg 's/=> result == self + other$/=> result >= self/'
	library op_where machines/x86_64/unsigned.evg '/method div(/,/= register_op(/s/where other != 0/where other > 1/' '/method div(/,/= register_op(/{/ensures /d;/by {trustme}/d}'
	library float machines/x86_64/float.evg '/method sqrt()/,/= register_op(/s/self >= 1.0 => (result >= 1.0 \&\& result <= self)/self >= 1.0 => (result >= 0.0 \&\& result <= self)/'
	library option std/option.evg '/method or_panic()/s/ensures self is Some \&\& result == (old(self) as Some)/ensures self is Some/'
	rm -f "$out"/cache/fresh-*.proofs
	fresh examples/hello.evg -o "$out/cold"
	head -c 24 "$out"/cache/fresh-*.proofs > "$out/before"
	printf x >> "$out/fresh"
	fresh examples/hello.evg -o "$out/warm"
	head -c 24 "$out"/cache/fresh-*.proofs > "$out/after"
	if cmp -s "$out/before" "$out/after" || ! cmp -s "$out/cold" "$out/warm"; then
		echo "FAIL proofs/compiler: another compiler trusted this one's proofs"
		failed=1
	fi
	return "$failed"
}
cached proofs/cases "glob tests/proofs/**" "glob core/**" "glob std/**" "glob machines/**" "glob platforms/**" "file examples/hello.evg" -- cases || failed=1
[ "$failed" = 0 ] && echo "proof tests pass"
exit "$failed"
