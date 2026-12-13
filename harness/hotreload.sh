#!/bin/bash
# The edit-run loop (README, "The plan", M5): every run of the client is
# journaled as `last`, and `quake3 +replay last +seek end` plays it again
# under whatever build there is now, and is live where it ended.
# usage: hotreload.sh BUILD
#
# 1. a short local game (golden.sh's mirror scene, ending in +quit) is run
#    with no journal cvars at all: it must leave last-journal.dat and
#    last-journaldata.dat in the home directory.
# 2. `+replay last +seek end` on a copy: the replay's statehash lines are
#    the recording's, its quit does not quit ("Journal replay done: live
#    from"), and it runs on, live, until the timeout stops it, having
#    added frames to the journal.
# 3. the same again on that journal: the replay is the first run and the
#    live part of the second, to the hash.
# 4. `savestate` and `+loadstate`: a state saved in the first run loads
#    into a run that is live at the save, having played the recording's
#    frames up to it.
. "$(dirname "$0")/common.sh"
q3h_baseq3_only hotreload.sh
BUILD=$1
export Q3H_NATIVE="ui cgame game"
fail=0
ok() { echo "hotreload: $1: PASS"; }
bad() { echo "hotreload: $1: FAIL ($2)"; fail=1; }
hashes() { grep -a '^statehash ' "$1"; }

q3h_client "$BUILD"
trap q3h_cleanup EXIT
q3h_display
O=$(q3h_fresh_home hotreload)
rmdir "$O/home"
SETS="+set fixedtime 100"
MAP="+devmap q3dm0 +wait 20 +setviewpos -1150 -1180 30 270 +wait 30"
client() { # client DIR LOG SECONDS ARGS...
	local dir=$1 log=$2 secs=$3
	shift 3
	( cd "$Q3H_BASE" && timeout -k 5 "$secs" "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" +set fs_homepath "$dir" \
		"${Q3H_CLIENT_CVARS[@]}" +set com_statehash 1 "$@" ) >"$log" 2>&1 </dev/null || true
}

mkdir -p "$O/h1"
client "$O/h1" "$O/rec.log" 120 $SETS $MAP +savestate mid +wait 5 +quit
J=$O/h1/baseq3
[ -s "$J/last-journal.dat" ] && [ -s "$J/last-journaldata.dat" ] \
	&& ok "every run is journaled as last ($(stat -c %s "$J/last-journal.dat") bytes of events)" \
	|| bad "last journal" "no last-journal.dat in $J"
n=$(hashes "$O/rec.log" | wc -l)
[ "$n" -gt 20 ] || bad "recording" "only $n statehash lines"

rm -rf "$O/h2"; cp -r "$O/h1" "$O/h2"
client "$O/h2" "$O/live1.log" 25 $SETS +replay last +seek end
if grep -aq 'Journal replay done: live from' "$O/live1.log"; then
	m=$(hashes "$O/live1.log" | wc -l)
	cmp -s <(hashes "$O/rec.log") <(hashes "$O/live1.log" | head -n "$n") \
		&& [ "$m" -gt "$n" ] \
		&& ok "+replay last +seek end: the recording's $n frames, then live ($((m - n)) more)" \
		|| bad "+replay last +seek end" "hash lines differ from the recording's, or no frame after it ($m of $n)"
else
	bad "+replay last +seek end" "never went live: $(grep -a 'journal\|Journal' "$O/live1.log" | head -3)"
fi

rm -rf "$O/h3"; cp -r "$O/h2" "$O/h3"
client "$O/h3" "$O/live2.log" 25 $SETS +replay last +seek end
if grep -aq 'Journal replay done: live from' "$O/live2.log"; then
	m=$(hashes "$O/live1.log" | wc -l)
	cmp -s <(hashes "$O/live1.log" | head -n "$((m - 30))") <(hashes "$O/live2.log" | head -n "$((m - 30))") \
		&& ok "the journal that grew replays as it was played" \
		|| bad "replay of the extended journal" "differs from the run that extended it"
else
	bad "replay of the extended journal" "never went live"
fi

if [ -s "$O/h1/baseq3/mid-state.dat" ]; then
	rm -rf "$O/h4"; mkdir -p "$O/h4/baseq3"; cp "$O/h1/baseq3/mid-state.dat" "$O/h4/baseq3/"
	client "$O/h4" "$O/load.log" 25 $SETS +loadstate mid
	k=$(hashes "$O/load.log" | wc -l)
	if grep -aq 'Journal replay done: live from' "$O/load.log" && [ "$k" -gt 5 ] \
		&& cmp -s <(hashes "$O/load.log" | head -n 5) <(hashes "$O/rec.log" | head -n 5); then
		ok "+loadstate: the saved state is replayed and live ($k frames)"
	else
		bad "+loadstate" "no live handover, or its frames are not the recording's ($k frames)"
	fi
else
	bad "+loadstate" "the first run saved no state"
fi
echo "== hotreload $BUILD: $([ $fail = 0 ] && echo PASS || echo FAIL)"
exit $fail
