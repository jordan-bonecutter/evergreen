#!/usr/bin/env bash
set -eu
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
root=$(cd "$here/../.." && pwd)
if ! command -v git > /dev/null; then
	echo "foreign skipped: no git"
	exit 0
fi
work=$root/build/foreign
rm -rf "$work"
mkdir -p "$work/remotes" "$work/app"
export EVG_CACHE=$work/cache
commit() {
	git -C "$1" add -A
	git -C "$1" -c user.email=evg@test -c user.name=evg commit -q -m "$2"
}
remote() {
	mkdir -p "$work/remotes/$1"
	git -C "$work/remotes/$1" init -q
	cp -r "$here/remotes/$1/." "$work/remotes/$1/"
	commit "$work/remotes/$1" one
	git -C "$work/remotes/$1" tag v1
}
remote shapes
remote colours
cached() {
	echo "$EVG_CACHE/mod/${work#/}/remotes/$1"
}
step() {
	echo "\$ $*" | sed "s#$compiler#evg#; s#$work#WORK#g; s#$root#ROOT#g"
	local status=0
	"$@" > "$work/out" 2>&1 || status=$?
	sed "s#$work#WORK#g" "$work/out"
	echo "status $status"
}
show() {
	echo "== $1"
	sed "s#$work#WORK#g" "$1"
}
{
	cd "$work/app"
	step "$compiler" mod init
	show evg.mod
	cp "$here/app/main.evg" main.evg
	step "$compiler" get "file://$work/remotes/shapes@v1"
	step "$compiler" get "file://$work/remotes/colours@v1"
	show evg.mod
	show evg.sum
	step "$compiler" . --root "$root" --check -o "$work/program"
	step "$work/program"
	cp evg.mod "$work/mod.before"
	cp evg.sum "$work/sum.before"
	step "$compiler" get "file://$work/remotes/shapes@v1"
	cmp evg.mod "$work/mod.before" && cmp evg.sum "$work/sum.before" && echo "the same version again changes nothing"
	cp "$here/remotes/moved/square.evg" "$work/remotes/shapes/square.evg"
	commit "$work/remotes/shapes" moved
	git -C "$work/remotes/shapes" tag -f v1 > /dev/null
	git -C "$work/remotes/shapes" tag v2
	mv "$(cached shapes@v1)" "$work/kept"
	step "$compiler" get "file://$work/remotes/shapes@v1"
	mv "$work/kept" "$(cached shapes@v1)"
	echo "changed" >> "$(cached shapes@v1)/square.evg"
	step "$compiler" get "file://$work/remotes/shapes@v1"
	step "$compiler" get "file://$work/remotes/shapes@v2"
	show evg.mod
	show evg.sum
	cp "$here/app/perimeter.evg" main.evg
	step "$compiler" . --root "$root" -o "$work/moved"
	step "$work/moved"
	cp "$here/app/main.evg" main.evg
	mv "$(cached colours@v1)" "$work/kept"
	step "$compiler" . --root "$root" -o "$work/missing"
	mv "$work/kept" "$(cached colours@v1)"
	mkdir shapes
	step "$compiler" . --root "$root" -o "$work/hidden"
	step "$compiler" get "file://$work/remotes/shapes@v2"
	rmdir shapes
	mkdir -p "$work/remotes/std"
	step "$compiler" get "file://$work/remotes/std@v1"
	cp evg.sum "$work/sum.renamed"
	sed -i 's/^shapes /forms /' evg.mod
	cp "$here/app/renamed.evg" main.evg
	step "$compiler" . --root "$root" --check -o "$work/renamed"
	step "$work/renamed"
	cmp evg.sum "$work/sum.renamed" && echo "evg.sum is keyed by the url, so renaming the module leaves it as it was"
	show evg.mod
	show evg.sum
	mkdir forms
	step "$compiler" get "file://$work/remotes/shapes@v2"
	rmdir forms
	step "$compiler" get "file://$work/remotes/shapes@v2"
	show evg.mod
	rm evg.mod
	step "$compiler" get "file://$work/remotes/shapes@v2"
} > "$work/transcript"
cmp "$work/transcript" "$here/expected.out"
echo "foreign ok: evg get fetches a git module into the cache, writes evg.mod and evg.sum, a program uses it by its short name, the same version again changes nothing, a version whose tree moved is refused, a module's own evg.mod is noted and not followed, a local folder or a missing fetch is named, and renaming a module in evg.mod keeps its tree and its sum"
