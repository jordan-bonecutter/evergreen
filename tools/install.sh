#!/usr/bin/env bash
set -e
set -o pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
bin=${EVG_BIN:-$HOME/.local/bin}
commit=$(git diff --quiet 2>/dev/null && git diff --cached --quiet 2>/dev/null && git rev-parse HEAD 2>/dev/null | cut -c1-32 || true)
cargo build --release --quiet --manifest-path seed/Cargo.toml
mkdir -p build "$bin"
./seed/target/release/seed compiler/main.evg --stamp $commit -o build/stage1
./build/stage1 compiler/bundler -o build/bundler
./build/bundler . build/library.bundle
./build/stage1 compiler/main.evg --bundle build/library.bundle --stamp $commit -o build/stage2
./build/stage2 compiler/lsp --bundle build/library.bundle -o build/evergreen-lsp.next
mv build/evergreen-lsp.next build/evergreen-lsp
place() {
	cp "$1" "$bin/$2.new"
	mv "$bin/$2.new" "$bin/$2"
	echo "installed $bin/$2 ($(stat -c %s "$bin/$2") bytes, library carried inside)"
}
place build/stage2 evg
place build/evergreen-lsp evergreen-lsp
if command -v tree-sitter > /dev/null && command -v cc > /dev/null; then
	(
		cd editor/tree-sitter-evergreen
		tree-sitter generate
		cc -shared -fPIC -O2 -I src src/parser.c -o parser/evergreen.so.next
		mv parser/evergreen.so.next parser/evergreen.so
		echo "installed editor/tree-sitter-evergreen/parser/evergreen.so"
	)
else
	echo "editor parser not rebuilt: tree-sitter or cc missing"
fi
if [ -n "$commit" ]; then
	echo "commit $(git rev-parse HEAD)"
else
	echo "built from uncommitted changes on $(git rev-parse --short HEAD)"
fi
