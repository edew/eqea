#!/bin/bash
# Journal and replay (id's com_journal, restored): a recorded run replays to
# the same state hashes and the same frames, every time.
# usage: replay.sh BUILD
#
# 1. q3sim (the dedicated server on a virtual clock, no sleeping): a 60 s
#    bot match scripted by console lines, run twice (no journal: the sim is
#    a function of its script), then recorded, then replayed on q3sim and on
#    q3ded. Every run prints `statehash FRAME TIME SERVER CLIENT` per frame
#    (com_statehash 1); the streams must be identical.
# 2. q3ded on the real clock with real sleeping, three bots: recorded, then
#    replayed twice at CPU speed.
# 3. the client, golden.sh's demo and mirror scenes: recorded under
#    journal 1, whose frames must still be harness/golden/*.sha256; replayed
#    twice, frames and hashes identical to the recording.
# A journal is journal.dat and journaldata.dat in the run's fs_homepath game
# directory; a replay is the same command line with journal 2 on a copy.
. "$(dirname "$0")/common.sh"
q3h_baseq3_only replay.sh
BUILD=$1
export Q3H_NATIVE="ui cgame game"
G=$Q3H_ROOT/harness/golden
fail=0
ok() { echo "replay: $1: PASS"; }
bad() { echo "replay: $1: FAIL ($2)"; fail=1; }

# hashes LOG -> its statehash lines
hashes() { grep -a '^statehash ' "$1"; }
# same_hashes NAME LOG LOG... -> every log has the first one's stream
same_hashes() {
	local name=$1 first=$2 f n
	shift 2
	n=$(hashes "$first" | wc -l)
	[ "$n" -gt 10 ] || { bad "$name" "only $n statehash lines in $first"; return; }
	for f in "$@"; do
		cmp -s <(hashes "$first") <(hashes "$f") || { bad "$name" "$f differs from $first"; return; }
	done
	ok "$name ($n frames)"
}

q3h_server "$BUILD"
BASE=$Q3H_BASE
SIM=$Q3H_ROOT/build/$BUILD/q3sim
[ -e "$SIM" ] || { echo "missing $SIM" >&2; exit 2; }

# ---- 1. q3sim
O=$(q3h_fresh_home replay-sim)
rmdir "$O/home"
cat >"$O/script.txt" <<SCRIPT
# MS console command
1000 addbot sarge 4
1000 addbot doom 4
1500 addbot major 3
60000 quit
SCRIPT
sim() { # sim DIR MODE LOG: a run of the match; MODE the journal cvar
	( cd "$BASE" && "$SIM" -echo -script "$O/script.txt" +set fs_basepath "$BASE" +set fs_homepath "$1" \
		+set vm_game 0 +set journal "$2" +set com_statehash 1 +set bot_enable 1 +set g_doWarmup 0 \
		+map q3dm7 ) >"$3" 2>&1 </dev/null
}
rm -rf "$O"/h*; mkdir -p "$O/h0" "$O/h1" "$O/h4"
sim "$O/h0" 0 "$O/plain-a.log"
sim "$O/h4" 0 "$O/plain-b.log"
same_hashes "q3sim twice, no journal" "$O/plain-a.log" "$O/plain-b.log"
sim "$O/h1" 1 "$O/rec.log"
cp -r "$O/h1" "$O/h2"; cp -r "$O/h1" "$O/h3"
sim "$O/h2" 2 "$O/rep1.log"
sim "$O/h3" 2 "$O/rep2.log"
same_hashes "q3sim record, replay twice" "$O/rec.log" "$O/rep1.log" "$O/rep2.log"
same_hashes "q3sim recorded = unjournaled" "$O/plain-a.log" "$O/rec.log"

# ---- 2. q3ded, real clock
O=$(q3h_fresh_home replay-ded)
rmdir "$O/home"
mkdir -p "$O/h1"
ded() { # ded DIR MODE LOG
	( cd "$BASE" && timeout -k 5 300 "${Q3H_CMD[@]}" +set fs_basepath "$BASE" +set fs_homepath "$1" \
		+set dedicated 1 +set vm_game 0 +set journal "$2" +set com_statehash 1 +set bot_enable 1 \
		+set sv_pure 0 +set g_doWarmup 0 +map q3dm7 +addbot sarge 4 +addbot doom 4 +addbot major 3 \
		+wait 800 +quit ) >"$3" 2>&1 </dev/null
}
ded "$O/h1" 1 "$O/rec.log"
cp -r "$O/h1" "$O/h2"; cp -r "$O/h1" "$O/h3"
ded "$O/h2" 2 "$O/rep1.log"
ded "$O/h3" 2 "$O/rep2.log"
same_hashes "q3ded real clock, record, replay twice" "$O/rec.log" "$O/rep1.log" "$O/rep2.log"

# ---- 3. the client
q3h_client "$BUILD"
trap q3h_cleanup EXIT
q3h_display
S=home/baseq3/screenshots
DEMO="+set nextdemo quit +demo four"
MAP="+set fixedtime 100 +set cl_avidemo 10"
SCENES=(
	"demo|+set cl_avidemo 10 $DEMO"
	"mirror|$MAP +devmap q3dm0 +wait 20 +setviewpos -1150 -1180 30 270 +wait 30 +quit"
)
client() { # client DIR MODE LOG ARGS...
	local dir=$1 mode=$2 log=$3
	shift 3
	rm -rf "$dir/baseq3/screenshots"
	( cd "$Q3H_BASE" && timeout -k 5 120 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" +set fs_homepath "$dir" \
		"${Q3H_CLIENT_CVARS[@]}" +set journal "$mode" +set com_statehash 1 "$@" ) >"$log" 2>&1 </dev/null
}
for sc in "${SCENES[@]}"; do
	name=${sc%%|*}
	read -ra args <<<"${sc#*|}"
	O=$(q3h_fresh_home "replay-$name")
	rmdir "$O/home"
	mkdir -p "$O/h1"
	client "$O/h1" 1 "$O/rec.log" "${args[@]}"
	for r in 2 3; do
		rm -rf "$O/h$r"; cp -r "$O/h1" "$O/h$r"
	done
	(cd "$O/h1/baseq3/screenshots" && sha256sum shot*.tga) >"$O/rec.sha256"
	cmp -s "$O/rec.sha256" "$G/$name.sha256" && ok "$name recorded = golden ($(wc -l <"$O/rec.sha256") frames)" \
		|| bad "$name recorded = golden" "frames differ from harness/golden/$name.sha256"
	for r in 2 3; do
		client "$O/h$r" 2 "$O/rep$((r - 1)).log" "${args[@]}"
		(cd "$O/h$r/baseq3/screenshots" && sha256sum shot*.tga) >"$O/rep$((r - 1)).sha256"
	done
	same_hashes "$name client record, replay twice" "$O/rec.log" "$O/rep1.log" "$O/rep2.log"
	cmp -s "$O/rec.sha256" "$O/rep1.sha256" && cmp -s "$O/rec.sha256" "$O/rep2.sha256" \
		&& ok "$name replayed frames identical" || bad "$name replayed frames" "differ from the recording"
done
echo "== replay $BUILD: $([ $fail = 0 ] && echo PASS || echo FAIL)"
exit $fail
