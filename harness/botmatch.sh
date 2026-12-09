#!/bin/bash
# A timed bot match under the sanitizers: BUILD's q3ded (sv_pure 1) plays a
# free-for-all with bots until the timelimit, then quits through "nextmap";
# a client of the same build stays connected the whole time. Both must run
# without an AddressSanitizer or UndefinedBehaviorSanitizer report.
# usage: botmatch.sh BUILD RUNNAME [MINUTES] [MAP] [GAMETYPE]
# Use the x64-vk-asan build (cargo xtask dist x64-vk-asan --asan); the client runs on Xvfb.
# Under Q3H_GAME=missionpack it is a team match instead: GAMETYPE ctf
# (default) or 1fctf on MAP (default mpteam1), capturelimit 8, two bots on
# red with the client (which joins with "team red") and three on blue; the
# match ends at the timelimit or the capturelimit.
# With Q3H_NATIVE (common.sh) the server runs sv_pure 0, so the client keeps
# its native modules after connecting (a pure server makes 1.32 reload the
# QVMs) and they run the whole match. gate.sh's net.sh keeps sv_pure 1.
. "$(dirname "$0")/common.sh"
B=$1 RUN=$2 MIN=${3:-10}
if [ "$Q3H_GAME" = baseq3 ]; then
	MAP=${4:-q3dm7}
	MODE=(+set fraglimit 0)
	BOTS=(+addbot sarge 4 +addbot doom 4 +addbot major 3 +addbot visor 3 +addbot anarki 2)
	TEAM=
	ENDS='Timelimit hit'
else
	MAP=${4:-mpteam1}
	case ${5:-ctf} in
	ctf) GT=4 ;;
	1fctf) GT=5 ;;
	*) echo "botmatch.sh: GAMETYPE ctf or 1fctf, not $5" >&2; exit 2 ;;
	esac
	MODE=(+set g_gametype "$GT" +set fraglimit 0 +set capturelimit 8)
	BOTS=(+addbot sarge 4 red +addbot doom 4 red +addbot major 3 blue +addbot visor 3 blue +addbot anarki 2 blue)
	TEAM="team red; "
	ENDS='Timelimit hit|Capturelimit hit'
fi
PORT=${Q3H_PORT:-$Q3H_PORT_SERVER}
O=$(q3h_fresh_home "$RUN")
rmdir "$O/home"
mkdir -p "$O/server" "$O/client"
export ASAN_OPTIONS=${ASAN_OPTIONS:-detect_leaks=0:abort_on_error=0}
export UBSAN_OPTIONS=${UBSAN_OPTIONS:-print_stacktrace=1}
SRVPID= CLPID=
# The PIDs are timeout(1) processes: kill the game under them too.
kill9() {
	pkill -9 -P "$1" 2>/dev/null || true
	kill -9 "$1" 2>/dev/null || true
}
cleanup() {
	[ -n "$CLPID" ] && kill9 "$CLPID"
	[ -n "$SRVPID" ] && kill9 "$SRVPID"
	q3h_cleanup
}
trap cleanup EXIT
LIMIT=$((MIN * 60 + 180))
PURE=1
[ -n "$Q3H_NATIVE" ] && PURE=0

# "nextmap" is reset by the map command, so set it afterwards: the server
# quits at the end of the match's intermission.
q3h_server "$B"
( cd "$Q3H_BASE" && exec timeout -k 5 $LIMIT "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" \
	+set fs_homepath "$O/server" +set logfile 2 +set dedicated 1 +set sv_pure "$PURE" \
	+set net_port "$PORT" +set vm_game "$Q3H_VM_GAME" +set g_log games.log +set bot_enable 1 \
	"${MODE[@]}" +set timelimit "$MIN" +set g_doWarmup 0 \
	+map "$MAP" +set nextmap quit "${BOTS[@]}" \
	) </dev/null >"$O/server/stdout.log" 2>&1 &
SRVPID=$!
SL=$O/server/$Q3H_GAME/qconsole.log
# the last bot in: 1.32's Anarki is ^1A^2n^3a^4r^5k^6i in both games
for i in $(seq 600); do
	grep -aqF 'k^6i^7 entered the game' "$SL" 2>/dev/null && break
	sleep 0.1
done

# The intermission only ends once the human client is ready, which it shows
# by firing: keep the client firing all match. (A cfg, because '+' splits
# the command line.) In a team match it also asks for the red team: a
# command the server ignores once it is on red (and, at the intermission,
# turns into chat). It asks once per eight shots (560 frames, about 3 s
# on Xvfb): sv_floodProtect drops a client command that comes within a
# second of the one before and starts the second again, so asking once a
# shot (70 frames, under 0.4 s) was dropped every time, and the client got
# onto red only after a frame hitch of a second (an ASan build's, now and
# then).
mkdir -p "$O/client/$Q3H_GAME"
cat >"$O/client/$Q3H_GAME/harness-fire.cfg" <<CFG
set harness_shot "+attack; wait 10; -attack; wait 60"
set harness_fire "${TEAM}vstr harness_shot; vstr harness_shot; vstr harness_shot; vstr harness_shot; vstr harness_shot; vstr harness_shot; vstr harness_shot; vstr harness_shot; vstr harness_fire"
vstr harness_fire
CFG
q3h_client "$B"
q3h_display
( cd "$Q3H_BASE" && exec timeout -k 5 $LIMIT "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" \
	+set fs_homepath "$O/client" "${Q3H_CLIENT_CVARS[@]}" +set name harnessclient \
	+set net_port "$((PORT + 10))" \
	+connect "localhost:$PORT" +exec harness-fire.cfg ) >"$O/client/stdout.log" 2>&1 &
CLPID=$!

set +e
wait "$SRVPID"
src=$?
SRVPID=
set -e
# The client drops to the menu when the server quits; give it time to show
# any report from the disconnect, then stop it.
sleep 5
kill9 "$CLPID"
CLPID=
CL=$O/client/$Q3H_GAME/qconsole.log
ok=1
check() { # FILE PATTERN WHAT
	if grep -aq "$2" "$1" 2>/dev/null; then echo "  ok   $3"; else echo "  FAIL $3"; ok=0; fi
}
nosan() { # FILE WHAT
	local n
	n=$(grep -acE 'runtime error|==[0-9]+==ERROR|SUMMARY: (Address|Undefined)' "$1" || true)
	if [ "$n" = 0 ]; then echo "  ok   $2: no sanitizer reports"; else
		echo "  FAIL $2: $n sanitizer lines"
		grep -aE -A8 'runtime error|==[0-9]+==ERROR' "$1" | head -40 | sed 's/^/       /'
		ok=0
	fi
}
echo "bot match $B on $MAP${GT:+ (g_gametype $GT)}, $MIN minutes ($RUN):"
check "$SL" 'harnessclient^7 entered the game' "server: client entered the game"
check "$CL" 'harnessclient^7 entered the game' "client: entered the game"
# A team match tied at the timelimit goes to sudden death (id's
# CheckExitRules: ScoreIsTied() waits for the next capture), which logs
# nothing and can outlast the harness's timeout: that counts as the end
# when games.log's clock passed the timelimit, and the timeout's kill
# (exit 124) is then expected.
GL=$O/server/$Q3H_GAME/games.log
last=$(grep -aoE '^ *[0-9]+:[0-9]+' "$GL" 2>/dev/null | tail -1 | tr -d ' ')
secs=0
case ${last:-} in *:*) secs=$((10#${last%%:*} * 60 + 10#${last##*:})) ;; esac
sudden=0
if grep -aqE "$ENDS" "$SL" 2>/dev/null; then
	echo "  ok   server: match ran to the end ($(grep -aoE -m1 "$ENDS" "$SL"))"
elif [ -n "$TEAM" ] && [ "${last:-}" ] && [ "$secs" -ge $((MIN * 60)) ]; then
	echo "  ok   server: tied at the timelimit, sudden death until $last (id's rule)"
	sudden=1
else
	echo "  FAIL server: match did not reach $ENDS"
	ok=0
fi
# the userinfo the server logs carries the team: t\1 is red
[ -z "$TEAM" ] || check "$SL" 'ClientUserinfoChanged: [0-9]* n\\harnessclient\\t\\1\\' "server: client joined the red team"
check "$SL" 'Kill: ' "server: bots fragged"
if [ "$src" = 0 ]; then echo "  ok   server quit cleanly (exit 0)"
elif [ "$sudden" = 1 ] && [ "$src" = 124 ]; then echo "  ok   server stopped by the timeout in sudden death (exit 124)"
else echo "  FAIL server exit $src"; ok=0; fi
grep -aq 'harnessclient' "$SL" && ! grep -aq 'harnessclient.*\(timed out\|dropped\)' "$SL" &&
	echo "  ok   client never dropped" || { echo "  FAIL client dropped"; ok=0; }
# Q3H_NATIVE: each named module run natively (the one linked in, for
# Q3H_GAME) and never as a QVM
for m in $Q3H_NATIVE; do
	case $m in game) f=$O/server/stdout.log v=qagame ;; *) f=$O/client/stdout.log v=$m ;; esac
	if grep -aq "VM_Create($v): native module $Q3H_GAME/$v linked in" "$f" && ! grep -aq "Loading vm file vm/$v.qvm" "$f"; then
		echo "  ok   native $v all match"
	else
		echo "  FAIL native $v: not run natively, or a QVM was loaded too"
		ok=0
	fi
done
nosan "$O/server/stdout.log" server
nosan "$O/client/stdout.log" client
echo "  frags: $(grep -ac 'Kill: ' "$SL" || true)"
[ -z "$TEAM" ] || echo "  red/blue score: $(grep -a '^red:' "$SL" | tail -1 | sed 's/^red://; s/  *blue:/ \/ /')"
[ $ok = 1 ] && echo "result: PASS" || echo "result: FAIL"
[ $ok = 1 ]
