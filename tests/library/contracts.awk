function flush() {
	if (key != "" && text ~ /(ensures|where)/) {
		n = ++count[kind "/" key]
		print kind "/" key "#" n "\t" text
	}
	key = ""; text = ""; open = 0
}
FNR == 1 { flush(); kind = FILENAME; sub(/.*\//, "", kind); sub(/\.evg$/, "", kind); outer = "" }
/^\t*ideal fn [A-Za-z_]+/ { flush(); outer = $0; sub(/^\t*ideal fn /, "", outer); sub(/\(.*/, "", outer) }
/^\t*(return )?(method|mut method&|method&|fn) ?[A-Za-z_]*\(/ && !/^ideal/ {
	flush()
	line = $0; sub(/^\t*(return )?/, "", line)
	name = line; sub(/^(mut method&|method&|method|fn) ?/, "", name); sub(/\(.*/, "", name)
	key = (name == "" ? outer : name)
	text = line; open = 1
	if (line ~ /by \{trustme\}|= (register|stack)_op|\{$/) { sub(/ *(by \{trustme\}|= (register|stack)_op).*/, "", text); flush() }
	next
}
open {
	line = $0; sub(/^\t*/, "", line)
	if (line ~ /^(by \{trustme\}|= (register|stack)_op|\{)/) { flush(); next }
	text = text " " line
}
END { flush() }
