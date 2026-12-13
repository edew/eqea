#!/bin/bash
# Names the first frame and the first field two runs differ in: the same
# q3sim run (a console script and engine arguments) on two builds, or on
# one build twice with other arguments (build A's, then build B's; the
# same name twice compares two runs of one build, for example
# `+set vm_game 0` against `+set vm_game 2` after the arguments).
# usage: bisect.sh BUILD_A BUILD_B SCRIPT [ENGINE ARGS...] [-- ARGS_B...]
#
# Both runs print `statehash FRAME TIME SERVER CLIENT` per frame
# (com_statehash 1); the first line that differs names the frame. Both are
# run again to that frame with com_statehash 2 (`-until`), which prints
# `statedelta FRAME server|client PATH = VALUE` for each field that changed,
# and the first delta line of that frame that one run lacks or has another
# value of is the field. Exit status 1 if the runs differ.
#
# SCRIPT is q3sim's `MS command` file. The runs are on fresh home
# directories, `+set journal 0`, unless the arguments say otherwise. Under
# `-- ARGS_B...` run B has its own arguments after the common ones, e.g.
#   bisect.sh x64-vk x64-vk script.txt +map q3dm7 +set vm_game 0 -- +set vm_game 2
# Q3H_NATIVE applies to both as for the other scripts.
. "$(dirname "$0")/common.sh"
A=${1:?usage: bisect.sh BUILD_A BUILD_B SCRIPT [ENGINE ARGS...] [-- ARGS_B...]}
B=${2:?usage: bisect.sh BUILD_A BUILD_B SCRIPT [ENGINE ARGS...] [-- ARGS_B...]}
SCRIPT=$(readlink -f "${3:?usage: bisect.sh BUILD_A BUILD_B SCRIPT [ENGINE ARGS...] [-- ARGS_B...]}")
shift 3
ARGS=()
ARGS_B=()
while [ $# -gt 0 ]; do
	[ "$1" = -- ] && { shift; ARGS_B=("$@"); break; }
	ARGS+=("$1")
	shift
done
q3h_server "$A"
BASE=$Q3H_BASE
O=$(q3h_fresh_home bisect)
rmdir "$O/home"
SIM_A=$Q3H_ROOT/build/$A/q3sim
SIM_B=$Q3H_ROOT/build/$B/q3sim
for s in "$SIM_A" "$SIM_B"; do [ -e "$s" ] || { echo "missing $s" >&2; exit 2; }; done

# run SIM DIR LOG HASHLEVEL UNTIL ARGS...
run() {
	local sim=$1 dir=$2 log=$3 level=$4 until=$5
	shift 5
	rm -rf "$dir"
	mkdir -p "$dir"
	local u=()
	[ "$until" = - ] || u=(-until "$until")
	( cd "$BASE" && "$sim" -echo -script "$SCRIPT" "${u[@]}" +set fs_basepath "$BASE" +set fs_homepath "$dir" \
		+set journal 0 +set com_statehash "$level" "$@" ) >"$log" 2>&1 </dev/null || true
}

q3h_vm_cvars "$A"
run "$SIM_A" "$O/a" "$O/a.log" 1 - "${Q3H_VM_CVARS[@]}" "${ARGS[@]}"
q3h_vm_cvars "$B"
run "$SIM_B" "$O/b" "$O/b.log" 1 - "${Q3H_VM_CVARS[@]}" "${ARGS[@]}" "${ARGS_B[@]}"
grep -a '^statehash ' "$O/a.log" >"$O/a.hash"
grep -a '^statehash ' "$O/b.log" >"$O/b.hash"
na=$(wc -l <"$O/a.hash")
nb=$(wc -l <"$O/b.hash")
[ "$na" -gt 0 ] && [ "$nb" -gt 0 ] || { echo "bisect: no statehash lines (A: $na, B: $nb): see $O/a.log, $O/b.log"; exit 2; }
n=$((na < nb ? na : nb))
line=$(cmp <(head -n "$n" "$O/a.hash") <(head -n "$n" "$O/b.hash") 2>/dev/null | sed -n 's/.*line \([0-9]*\)$/\1/p' || true)
if [ -z "$line" ]; then
	echo "bisect: identical for $n frames (A $na, B $nb)"
	exit 0
fi
read -r _ frame time sa ca <<<"$(sed -n "${line}p" "$O/a.hash")"
read -r _ _ _ sb cb <<<"$(sed -n "${line}p" "$O/b.hash")"
echo "bisect: first difference at frame $frame ($time ms)"
echo "bisect: server hash $sa $sb"
echo "bisect: client hash $ca $cb"
q3h_vm_cvars "$A"
run "$SIM_A" "$O/a2" "$O/a2.log" 2 "$frame" "${Q3H_VM_CVARS[@]}" "${ARGS[@]}"
q3h_vm_cvars "$B"
run "$SIM_B" "$O/b2" "$O/b2.log" 2 "$frame" "${Q3H_VM_CVARS[@]}" "${ARGS[@]}" "${ARGS_B[@]}"
grep -a "^statedelta $frame " "$O/a2.log" | LC_ALL=C sort >"$O/a.delta"
grep -a "^statedelta $frame " "$O/b2.log" | LC_ALL=C sort >"$O/b.delta"
# the first line (in path order) in one and not the other
first=$(LC_ALL=C comm -3 "$O/a.delta" "$O/b.delta" | head -n 2 | sed 's/^\t*//')
if [ -z "$first" ]; then
	echo "bisect: no field named: the hashes cover state the dump does not"
else
	echo "$first" | sed 's/^/bisect: /'
fi
exit 1
