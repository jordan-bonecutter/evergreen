#!/usr/bin/env bash
# inputs: examples/rattle/exprc/**
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
compiler=${1:?usage: check.sh path/to/evergreen-compiler}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
failed=0

fail() {
	echo "FAIL $1"
	failed=1
}

if ! "$compiler" "$here/main.evg" ${CHECK:+--check} -o "$work/exprc"; then
	echo "FAIL exprc does not compile"
	exit 1
fi

# brief NAME prints the start of an expression, for messages.
brief() {
	printf '%s' "${1:0:60}"
}

# agree EXPRESSION [EXPECTED] compiles and interprets the expression. The
# two must print the same number, and EXPECTED when it is given.
agree() {
	local expression=$1 interpreted compiled
	if ! interpreted=$(printf '%s\n' "$expression" | "$work/exprc" eval); then
		fail "eval rejects: $(brief "$expression")"
		return
	fi
	if ! printf '%s\n' "$expression" | "$work/exprc" >"$work/program"; then
		fail "compile rejects: $(brief "$expression")"
		return
	fi
	chmod +x "$work/program"
	if ! compiled=$("$work/program"); then
		fail "program fails: $(brief "$expression")"
		return
	fi
	[ "$compiled" = "$interpreted" ] ||
		fail "program prints $compiled, eval prints $interpreted: $(brief "$expression")"
	[ $# -lt 2 ] || [ "$interpreted" = "$2" ] ||
		fail "eval prints $interpreted, expected $2: $(brief "$expression")"
}

# reject TEXT expects both modes to exit with 1 and print nothing.
reject() {
	local mode output status
	for mode in "" eval; do
		output=$(printf '%s' "$1" | "$work/exprc" $mode 2>/dev/null)
		status=$?
		[ "$status" = 1 ] && [ -z "$output" ] ||
			fail "malformed input is not rejected (exit $status): $(brief "$1")"
	done
}

# chain COUNT prints 1 2 add 3 mul 4 sub ..., COUNT operators deep on the left.
chain() {
	awk -v count="$1" 'BEGIN {
		split("add mul sub xor or and", ops, " ")
		printf "1"
		for (i = 1; i <= count; i++) {
			printf " %d %s", i * 7919 % 1000 + 2, ops[i % 6 + 1]
			if (i % 5 == 0) printf " neg"
			if (i % 7 == 0) printf " not"
		}
	}'
}

# tower COUNT prints 1 2 ... add sub mul ..., COUNT operators deep on the right.
tower() {
	awk -v count="$1" 'BEGIN {
		split("add sub mul xor", ops, " ")
		for (i = 0; i <= count; i++) printf "%d ", i * 31 % 977 + 1
		for (i = 1; i <= count; i++) printf "%s ", ops[i % 4 + 1]
	}'
}

agree '1 2 add 7 mul neg' -21
agree '0' 0
agree '7' 7
agree '-7' -7
agree '+7' 7
agree '5 neg' -5
agree '0 neg' 0
agree '5 not' -6
agree '0 not' -1
agree '2 3 add' 5
agree '2 3 sub' -1
agree '3 2 sub' 1
agree '6 7 mul' 42
agree '-6 7 mul' -42
agree '12 10 and' 8
agree '12 10 or' 14
agree '12 10 xor' 6
agree '-1 255 and' 255
agree '-256 255 or' -1
agree '-1 -1 xor' 0
agree '1 2 3 mul add' 7
agree '1 2 add 3 mul' 9
agree '1 2 add 3 4 add mul 5 6 sub xor' -22
agree '10 3 sub 2 sub' 5
agree '10 3 2 sub sub' 9
agree '2147483647' 2147483647
agree '2147483648' 2147483648
agree '-2147483648' -2147483648
agree '-2147483649' -2147483649
agree '4294967296 4294967296 mul' 0
agree '9223372036854775807' 9223372036854775807
agree '-9223372036854775808' -9223372036854775808
agree '9223372036854775807 1 add' -9223372036854775808
agree '-9223372036854775808 1 sub' 9223372036854775807
agree '-9223372036854775808 neg' -9223372036854775808
agree '-9223372036854775808 not' 9223372036854775807
agree '9223372036854775807 2 mul' -2
agree '3037000500 3037000500 mul' -9223372036709301616
agree '1311768467463790320 81985529216486895 xor' 1375589235370169119
agree '1000000007 1000000009 mul 998244353 mul' -5985261957399142337
agree $' 1\t2\r\n add  \n' 3
agree '1 neg not neg not neg not' -2
agree "$(chain 100)"
agree "$(chain 10000)"
agree "$(tower 10000)"
agree "$(chain 200000)"
agree "$(tower 200000)"

reject ''
reject ' '
reject '1 2'
reject 'add'
reject '1 add'
reject '1 neg neg 2 add add'
reject 'neg'
reject '1 foo'
reject '1 2 div'
reject '1 2 ADD'
reject '0x10'
reject '1.5'
reject '-'
reject '9223372036854775808'
reject '-9223372036854775809'
reject '1 2 add,'
reject "$(head -c 4096 /dev/urandom | tr -d '\0')"

[ "$failed" = 0 ] && echo "exprc ok"
exit "$failed"
