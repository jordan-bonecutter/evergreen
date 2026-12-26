#!/usr/bin/env bash
declare -gA cache_hashes=() cache_folders=()

cache_root() {
	if [ -n "${EVG_CACHE:-}" ]; then
		echo "$EVG_CACHE"
	elif [ -n "${XDG_CACHE_HOME:-}" ]; then
		echo "$XDG_CACHE_HOME/evg"
	elif [ -n "${HOME:-}" ]; then
		echo "$HOME/.cache/evg"
	fi
}

cache_compiler() {
	local magic
	magic=$(tail -c 8 "$1" | od -An -tx8 | tr -d ' \n')
	if [ "$magic" = 54494d4d4f435645 ] || [ "$magic" = 504d415453475645 ]; then
		head -c -24 "$1" | sha256sum
	else
		sha256sum < "$1"
	fi
}

cache_setup() {
	export EVG_TEST_ROOT=$PWD
	export EVG_TEST_ALL=$1
	export EVG_TEST_TALLY=$PWD/build/cache-tally
	export EVG_TEST_SINCE=$PWD/build/cache-since
	: > "$EVG_TEST_TALLY"
	: > "$EVG_TEST_SINCE"
	local root
	root=$(cache_root)
	if [ -z "$root" ]; then
		export EVG_TEST_CACHE=
		return
	fi
	export EVG_TEST_CACHE=$root/tests
	mkdir -p "$EVG_TEST_CACHE/manifests" "$EVG_TEST_CACHE/passes" "$EVG_TEST_CACHE/heard"
	EVG_TEST_ID=$({
		echo 1
		cache_compiler "$2"
		echo "windows=${EVG_WINDOWS-} online=${EVG_ONLINE-} audio=${EVG_AUDIO-} roots=${EVG_ROOT-}"
	} | sha256sum | cut -c1-64)
	export EVG_TEST_ID
}

cache_tally() {
	local ran cached
	ran=$(grep -c '^run$' "$EVG_TEST_TALLY" || true)
	cached=$(grep -c '^cached$' "$EVG_TEST_TALLY" || true)
	if [ "$cached" != 0 ]; then
		echo "steps that passed before with this compiler and these inputs were not run again; ./verify.sh --all runs them"
	fi
	echo "$ran run, $cached cached"
}

cache_count() {
	if [ -n "${EVG_TEST_TALLY:-}" ]; then
		echo "$1" >> "$EVG_TEST_TALLY"
	fi
}

cache_known() {
	[ -n "${cache_hashes[$1]+set}" ] && [ ! "$1" -nt "$EVG_TEST_SINCE" ]
}

cache_learn() {
	local line
	[ "$#" = 0 ] && return
	while read -r line; do
		cache_hashes[${line#*  }]=${line%% *}
	done < <(sha256sum -- "$@")
}

cache_folder() {
	local sources=("$1"/*.evg) each
	if [ -n "${cache_folders[$1]+set}" ] && [ ! "$1" -nt "$EVG_TEST_SINCE" ]; then
		for each in "${sources[@]}"; do
			if [ "$each" -nt "$EVG_TEST_SINCE" ]; then
				unset "cache_folders[$1]"
				break
			fi
		done
	else
		unset "cache_folders[$1]"
	fi
	if [ -z "${cache_folders[$1]+set}" ]; then
		cache_folders[$1]=
		if [ -e "${sources[0]}" ]; then
			cache_folders[$1]=$(grep -L '^fn main(' -- "${sources[@]}" 2>&1)
		fi
	fi
	REPLY=${cache_folders[$1]}
}

cache_glob() {
	(
		shopt -s globstar nullglob
		local found=() each
		for each in $1; do
			[ -f "$each" ] && found+=("$each")
		done
		if [ "${#found[@]}" != 0 ]; then
			sha256sum -- "${found[@]}"
		fi
	)
}

cache_tracked() {
	local found=() each
	while read -r each; do
		[ -f "$each" ] && found+=("$each")
	done < <(git ls-files -co --exclude-standard -- "$1")
	if [ "${#found[@]}" != 0 ]; then
		printf '%s\0' "${found[@]}" | xargs -0 sha256sum --
	fi
}

cache_tool() {
	local found
	found=$(command -v "$1" || true)
	if [ -z "$found" ]; then
		echo absent
	else
		stat -L -c '%n %s %Y' "$found"
	fi
}

cache_digest() {
	local lines=() line kind path files=() text=$1$'\n'
	[ "$PWD" = "$EVG_TEST_ROOT" ] || return 1
	mapfile -t lines
	for line in "${lines[@]}"; do
		path=${line#file }
		if [ "$path" != "$line" ] && [ -f "$path" ] && ! cache_known "$path"; then
			files+=("$path")
		fi
	done
	cache_learn "${files[@]}"
	for line in "${lines[@]}"; do
		kind=${line%% *}
		path=${line#* }
		case $kind in
		file)
			if [ -f "$path" ]; then
				text+="file $path ${cache_hashes[$path]}"$'\n'
			else
				text+="file $path absent"$'\n'
			fi
			;;
		folder)
			cache_folder "$path"
			text+="folder $path $REPLY"$'\n'
			;;
		probe)
			if [ -d "$path" ]; then
				text+="probe $path folder"$'\n'
			elif [ -e "$path" ]; then
				text+="probe $path file"$'\n'
			else
				text+="probe $path absent"$'\n'
			fi
			;;
		glob) text+="glob $path $(cache_glob "$path")"$'\n' ;;
		tracked) text+="tracked $path $(cache_tracked "$path")"$'\n' ;;
		tool) text+="tool $path $(cache_tool "$path")"$'\n' ;;
		env) text+="env $path ${!path-unset} ${!path+set}"$'\n' ;;
		*) return 1 ;;
		esac
	done
	REPLY=$(printf '%s' "$text" | sha256sum)
	REPLY=${REPLY%% *}
}

cache_normal() {
	local kinds=() paths=() kind path i=0
	while read -r kind path; do
		kinds+=("$kind")
		paths+=("$path")
	done
	[ "${#paths[@]}" = 0 ] && return
	printf '%s\0' "${paths[@]}" | xargs -0 realpath -ms --relative-base="$EVG_TEST_ROOT" -- | while read -r path; do
		echo "${kinds[$i]} $path"
		i=$((i + 1))
	done
}

cache_fresh() {
	local kind path
	while read -r kind path; do
		if [ "$kind" = file ] && [ "${path#build/}" = "$path" ] && [ "$path" -nt "$1" ]; then
			return 1
		fi
	done < "$2"
}

cached() {
	local name=$1 declared=()
	shift
	while [ "$1" != -- ]; do
		declared+=("$1")
		shift
	done
	shift
	if [ -z "${EVG_TEST_CACHE:-}" ]; then
		cache_count run
		"$@"
		return
	fi
	local action manifests manifest
	action=$({
		echo "$EVG_TEST_ID"
		printf '%s\0' "$name" "$@" -- "${declared[@]}"
		declare -f
	} | sha256sum)
	action=${action%% *}
	manifests=$EVG_TEST_CACHE/manifests/$action
	if [ "${EVG_TEST_ALL:-}" != 1 ] && [ -d "$manifests" ]; then
		for manifest in "$manifests"/*; do
			if cache_digest "$action" < "$manifest" && [ -e "$EVG_TEST_CACHE/passes/$REPLY" ]; then
				echo "ok (cached) $name"
				cache_count cached
				return 0
			fi
		done
	fi
	local heard status=0
	heard=$(mktemp "$EVG_TEST_CACHE/heard/XXXXXXXX")
	: > "$heard.since"
	export EVG_INPUTS=$heard
	"$@" || status=$?
	unset EVG_INPUTS
	cache_count run
	if [ "$status" != 0 ]; then
		rm -f "$heard" "$heard.since"
		return "$status"
	fi
	{
		if [ "${#declared[@]}" != 0 ]; then
			printf '%s\n' "${declared[@]}"
		fi
		cache_normal < "$heard"
	} | sort -u > "$heard.manifest"
	if ! grep -qv '^\(file\|folder\|probe\|glob\|tracked\|tool\|env\) ' "$heard.manifest" &&
		cache_fresh "$heard.since" "$heard.manifest" &&
		cache_digest "$action" < "$heard.manifest"; then
		mkdir -p "$manifests"
		manifest=$(sha256sum < "$heard.manifest")
		mv "$heard.manifest" "$manifests/${manifest%% *}"
		: > "$heard.pass"
		mv "$heard.pass" "$EVG_TEST_CACHE/passes/$REPLY"
	fi
	rm -f "$heard" "$heard.since" "$heard.manifest"
}

cached_script() {
	local script=$1 line word words globs=()
	line=$(grep -m1 '^# inputs:' "$script" || true)
	if [ -z "$line" ]; then
		cache_count run
		"${@:2}"
		return
	fi
	read -ra words <<< "${line#*:}"
	for word in "${words[@]}"; do
		case $word in
		tool:* | env:* | tracked:*) globs+=("${word%%:*} ${word#*:}") ;;
		*) globs+=("glob $word") ;;
		esac
	done
	globs+=("file $script" "env CHECK" "env EVG")
	cached "${script%/check.sh}" "${globs[@]}" -- "${@:2}"
}
