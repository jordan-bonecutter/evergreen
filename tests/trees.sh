#!/usr/bin/env bash
# inputs:
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.."
compiler=${EVG:-build/stage2}
mkdir -p build/tests
failed=0

each() {
	local i
	for ((i = 1; i <= $1; i++)); do
		printf "$2\n" "${@:3}" | sed "s/#/$i/g"
	done
}

tree() {
	printf 'use std::mem::box::Box;\n\ntype By0 = struct {\n\tsize: u64;\n};\n\n'
	for ((i = 1; i <= $1; i++)); do
		printf 'type By%d = struct {\n\tby: By%d;\n\tsize: u64;\n};\n\n' "$i" $((i - 1))
	done
	each "$1" 'type Wrapped# = struct {\n\tby: By#;\n\tinside: Box<Node>;\n};\n'
	printf 'type Body = pattern {\n\tText(String),\n'
	each "$1" '\tWrap#(Wrapped#),'
	printf '};\n\ntype Node = struct {\n\tbody: Body;\n\tname: String;\n\tcount: usize;\n};\n\n'
	printf 'fn edit(of: &mut Box<Node>) -> &mut Node {\n'
	printf '\t&mut **(&mut of.data as &mut owned(Node))\n}\n\n'
	printf 'impl Node {\n\tmethod& inside() -> Option<&Node> {\n\t\tmatch &self.body {\n'
	each "$1" '\t\t\tWrap#(of) => Option<&Node>::Some(of.inside.get()),'
	printf '\t\t\t_ => Option<&Node>::None(),\n\t\t}\n\t}\n\n'
	printf '\tmut method& within() -> Option<&mut Node> {\n\t\tmatch &mut self.body {\n'
	each "$1" '\t\t\tWrap#(of) => Option<&mut Node>::Some(edit(&mut of.inside)),'
	printf '\t\t\t_ => Option<&mut Node>::None(),\n\t\t}\n\t}\n}\n\n'
	printf 'fn grown(node: Node) -> Node {\n\tNode {\n\t\tbody: match node.body {\n'
	printf '\t\t\tText(text) => Body::Text(text),\n'
	each "$1" '\t\t\tWrap#(of) => Body::Wrap#(\n\t\t\t\tWrapped# { by: of.by, inside: Box<Node>::new(grown(of.inside.unbox())) }\n\t\t\t),'
	printf '\t\t},\n\t\tname: node.name,\n\t\tcount: node.count + 1,\n\t}\n}\n'
	cat << 'END'

fn deepest(top: &Node) -> &Node {
	let inside = top.inside();
	if inside is None { top } else { deepest(inside as Some) }
}

fn walked(top: &Node) -> &Node {
	let at = top;
	while at.inside() is Some {
		at = at.inside().or_panic();
	}
	at
}

fn last(top: &mut Node) -> &mut Node {
	if top.inside() is None {
		return top;
	}
	last(top.within().or_panic())
}

fn names(node: &Node, into: &mut Vec<str>) {
	into.push(node.name.as_str());
	let inside = node.inside();
	if inside is Some {
		names(inside as Some, into);
	}
}

fn rename(node: &mut Node) {
	node.name = "node {node.count}".into();
	let inside = node.within();
	if inside is Some {
		rename(inside as Some);
	}
}

fn wrapped(node: Node) -> Node {
	Node {
		body: Body::Wrap1(
			Wrapped1 { by: By1 { by: By0 { size: 0 }, size: 1 }, inside: Box<Node>::new(node) }
		),
		name: "wrap",
		count: node.count * 2,
	}
}

fn main() {
	let tree = wrapped(wrapped(Node { body: Body::Text("leaf"), name: "leaf", count: 7 }));
	tree = grown(tree);
	last(&mut tree).name = "last";
END
	printf '%s\n}\n' "$2"
}

cycle() {
	for ((i = 1; i <= $1; i++)); do
		printf 'type Kind%d = struct {\n\tname: String;\n' "$i"
		each "$1" '\tof#: Vec<Kind#>;'
		printf '};\n\nfn walk%d(kind: &mut Kind%d) {\n\tkind.name = "walked";\n' "$i" "$i"
		each "$1" '\tfor i in 0..kind.of#.len {\n\t\twalk#(kind.of#.try_index(i) as Some);\n\t}'
		printf '}\n\n'
	done
	printf 'fn main() {\n\tlet kinds = Vec<Kind1>::new();\n'
	printf '\tfor i in 0..kinds.len {\n\t\twalk1(kinds.try_index(i) as Some);\n\t}\n}\n'
}

used='	print("{deepest(&tree).name} {walked(&tree).count}\n");
	rename(&mut tree);
	let found = Vec<str>::new();
	names(&tree, &mut found);
	for name in found.iter() {
		print("{*name}\n");
	}'
kept='	let found = Vec<str>::new();
	names(&tree, &mut found);
	rename(&mut tree);
	for name in found.iter() {
		print("{*name}\n");
	};'
written() {
	local file=$1
	shift
	"$@" > "$file.next" && mv "$file.next" "$file"
}

minute() {
	local what=$1 code
	shift
	timeout 60 "$compiler" "$@"
	code=$?
	if [ "$code" = 124 ]; then
		echo "FAIL trees: compiling $what takes more than a minute"
	elif [ "$code" != 0 ]; then
		echo "FAIL trees: compiling $what fails"
	fi
	return "$code"
}

written build/tests/tree.evg tree 32 "$used"
if ! minute "a tree of 32 variants" build/tests/tree.evg --check -o build/tests/tree; then
	failed=1
elif [ "$(build/tests/tree)" != $'last 8\nnode 29\nnode 15\nnode 8' ]; then
	echo "FAIL trees: wrong output"
	failed=1
fi

written build/tests/tree_kept.evg tree 32 "$kept"
line=$(grep -n '^	for name in' build/tests/tree_kept.evg | cut -d: -f1)
expected="build/tests/tree_kept.evg:$line:2: this reference refers to \`tree\`, whose storage has been moved, dropped, reallocated or freed"
refused=$(timeout 60 "$compiler" build/tests/tree_kept.evg -o build/tests/tree_kept 2>&1)
if [ "$?" = 124 ]; then
	echo "FAIL trees: refusing names kept over a rename takes more than a minute"
	failed=1
elif [ "$refused" != "$expected" ]; then
	echo "FAIL trees: names kept over a rename are not refused with: $expected"
	failed=1
fi
written build/tests/cycle.evg cycle 8
if ! minute "8 types that hold each other" build/tests/cycle.evg --check -o build/tests/cycle; then
	failed=1
fi
[ "$failed" = 0 ] && echo "trees of 32 variants compile"
exit "$failed"
