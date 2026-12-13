#!/bin/bash
# What a rewind costs in a running client (README, "The plan", M5): the time
# to go back 10 s after SECONDS of play, with `rewind` (the engine is put
# back to the nearest snapshot and the journal replayed from there) and the
# way it was before (the client started again on the journal with
# `+replay last +seek MS`, a replay from the first frame).
# usage: rewind.sh BUILD [SECONDS] [BOTS]    (300 s and 3 bots by default; the replay
#        from the start is as long as the session, so this is about 12 minutes of
#        a lavapipe CPU at 300 s: run it as two jobs with Q3H_REWIND_PART=play and =start)
. "$(dirname "$0")/common.sh"
q3h_baseq3_only rewind.sh
BUILD=${1:?usage: rewind.sh BUILD [SECONDS] [BOTS]}
PLAY=${2:-300}
BOTS=${3:-3}
PART=${Q3H_REWIND_PART:-both}
XDO=$Q3H_ROOT/build/xdo
if ! command -v xdotool >/dev/null; then
	[ -x "$XDO/usr/bin/xdotool" ] || { echo "rewind.sh: no xdotool (see input.sh)" >&2; exit 2; }
	export PATH="$XDO/usr/bin:$PATH"
	export LD_LIBRARY_PATH="$XDO/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi
export Q3H_NATIVE=${Q3H_NATIVE:-"ui cgame game"}
q3h_client "$BUILD"
trap q3h_cleanup EXIT
q3h_display
O=$Q3H_OUT/rewind
[ "$PART" = start ] || { rm -rf "$O"; mkdir -p "$O/play/home/baseq3"; }
SETS="+set g_doWarmup 0 +set sv_pure 0 +set bot_enable 1"
BOTCMDS=""
for b in sarge doom major xaero; do
	[ "$BOTS" -gt 0 ] || break
	BOTCMDS="$BOTCMDS +addbot $b 4"
	BOTS=$((BOTS - 1))
done
now() { date +%s.%N; }
last_time() { grep -a '^statehash ' "$1" | tail -n 1 | cut -d' ' -f3; }

if [ "$PART" != start ]; then
	cat >"$O/play/home/baseq3/tt.cfg" <<'CFG'
bind g "rewind 10"
bind q "quit"
CFG
	( cd "$Q3H_BASE" && exec env Q3_TIMELINE_LOG=1 timeout -k 5 $((PLAY + 120)) "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" \
		+set fs_homepath "$O/play/home" "${Q3H_CLIENT_CVARS[@]}" +set com_statehash 1 $SETS \
		+exec tt.cfg +devmap q3dm0 +wait 20 $BOTCMDS ) >"$O/play.log" 2>&1 </dev/null &
	PID=$!
	until [ "$(last_time "$O/play.log" || echo 0)" -ge $((PLAY * 1000)) ] 2>/dev/null; do
		kill -0 $PID 2>/dev/null || { echo "rewind: the client ended early"; tail -5 "$O/play.log"; exit 1; }
		sleep 1
	done
	W=$(xdotool search --onlyvisible --name 'Quake III' | head -1)
	xdotool windowfocus "$W"
	# what the snapshots cost: the client's resident memory (it holds the ring)
	CPID=$(pgrep -P $PID | head -1)
	echo "rewind: client RSS after $PLAY s of play: $(awk '/^VmRSS/{ printf "%d MB", $2 / 1024 }' /proc/${CPID:-$PID}/status), $(grep -ac '^Timeline: snapshot at' "$O/play.log") snapshots taken"
	t0=$(now)
	xdotool key --delay 60 g
	until grep -aq 'Time travel: live at' "$O/play.log"; do
		kill -0 $PID 2>/dev/null || break
		sleep 0.05
	done
	t1=$(now)
	xdotool key --delay 60 q
	wait $PID 2>/dev/null || true
	grep -a 'Time travel' "$O/play.log" | sed 's/^/rewind: /'
	echo "rewind: after $PLAY s of play, 10 s back by rewind: $(echo "$t1 - $t0" | bc -l | cut -c1-5) s from the key to live"
	rm -rf "$O/start"
	mkdir -p "$O/start"
	cp -r "$O/play/home" "$O/start/home"
	[ "$PART" != play ] || exit 0
fi

# the same, the way it was: a new client replays the journal from its first frame
# to 10 s before where the recording ended (the journal the rewind cut at 10 s
# back, then went on: take the time it went live at)
ENDMS=$(grep -a -m1 'Journal replay done: live from' "$O/play.log" | sed 's/.*from \([0-9]*\) ms.*/\1/')
[ -n "$ENDMS" ] || ENDMS=$(grep -a 'Time travel: live at' "$O/play.log" | head -1 | sed 's/.*live at \([0-9]*\) ms.*/\1/')
rm -rf "$O/start/home/baseq3/screenshots"
t0=$(now)
( cd "$Q3H_BASE" && exec timeout -k 5 590 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" \
	+set fs_homepath "$O/start/home" "${Q3H_CLIENT_CVARS[@]}" +set com_statehash 1 $SETS \
	+replay last +seek "$ENDMS" ) >"$O/start.log" 2>&1 </dev/null &
PID=$!
until grep -aq 'Journal replay done: live from' "$O/start.log"; do
	kill -0 $PID 2>/dev/null || { echo "rewind: the replay ended without going live"; tail -5 "$O/start.log"; exit 1; }
	sleep 0.2
done
t1=$(now)
kill $PID 2>/dev/null || true
wait $PID 2>/dev/null || true
echo "rewind: the same by replay from the start (+replay last +seek $ENDMS): $(echo "$t1 - $t0" | bc -l | cut -c1-6) s from the start of the process to live"
