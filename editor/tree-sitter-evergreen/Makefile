# Builds parser/evergreen.so, which editor/nvim/treesitter.lua loads.
# Needs the tree-sitter CLI and a C compiler.

parser/evergreen.so: src/parser.c
	mkdir -p parser
	tree-sitter build --output $@.next
	mv $@.next $@

src/parser.c: grammar.js
	tree-sitter generate

test: src/parser.c
	tree-sitter test

clean:
	rm -rf src parser

.PHONY: test clean
