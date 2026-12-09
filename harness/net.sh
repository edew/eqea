#!/bin/bash
# Network interoperability: SERVERBUILD's q3ded with sv_pure 1 must accept a
# client of CLIENTBUILD that joins with +connect localhost, and the client
# must enter the game.
# usage: net.sh SERVERBUILD CLIENTBUILD RUNNAME
. "$(dirname "$0")/common.sh"
SB=$1 CB=$2 RUN=$3
PORT=${Q3H_PORT:-$Q3H_PORT_SERVER}
O=$(q3h_fresh_home "$RUN")
rmdir "$O/home"
mkdir -p "$O/server" "$O/client"
SRVPID=
cleanup() {
	[ -n "$SRVPID" ] && kill "$SRVPID" 2>/dev/null || true
	q3h_cleanup
}
trap cleanup EXIT

q3h_server "$SB"
( cd "$Q3H_BASE" && exec timeout -k 5 120 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" \
	+set fs_homepath "$O/server" +set logfile 2 +set dedicated 1 +set sv_pure 1 \
	+set net_port "$PORT" +set vm_game "$Q3H_VM_GAME" +set g_log games.log +set bot_enable 1 \
	+map q3dm17 +addbot sarge 1 ) </dev/null >"$O/server/stdout.log" 2>&1 &
SRVPID=$!
SL=$O/server/$Q3H_GAME/qconsole.log
for i in $(seq 100); do
	grep -aq 'entered the game' "$SL" 2>/dev/null && break # the bot
	sleep 0.1
done

q3h_client "$CB"
q3h_display
set +e
( cd "$Q3H_BASE" && timeout -k 5 120 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" \
	+set fs_homepath "$O/client" "${Q3H_CLIENT_CVARS[@]}" +set name harnessclient \
	+set net_port "$((PORT + 10))" \
	+connect "localhost:$PORT" +wait 400 +quit ) >"$O/client/stdout.log" 2>&1
crc=$?
set -e
sleep 0.5
CL=$O/client/$Q3H_GAME/qconsole.log
ok=1
check() { # FILE PATTERN WHAT
	if grep -aq "$2" "$1" 2>/dev/null; then echo "  ok   $3"; else echo "  FAIL $3"; ok=0; fi
}
nocheck() {
	if grep -aiq "$2" "$1" 2>/dev/null; then echo "  FAIL $3"; grep -ai "$2" "$1" | sed 's/^/       /'; ok=0; else echo "  ok   $3"; fi
}
echo "net $SB server <- $CB client ($RUN):"
check "$SL" 'harnessclient^7 entered the game' "server: client entered the game"
check "$CL" "on the pure list" "client: server is pure (paks on the pure list)"
check "$CL" 'CL_InitCGame' "client: loaded cgame"
check "$CL" 'harnessclient^7 entered the game' "client: entered the game"
nocheck "$SL" 'unpure\|pure checksum\|dropped' "server: no pure-check rejection or drop before quit"
nocheck "$CL" 'ERROR\|Server disconnected\|Unpure' "client: no error or disconnect"
[ "$crc" = 0 ] && echo "  ok   client exit 0" || { echo "  FAIL client exit $crc"; ok=0; }
kill -0 "$SRVPID" 2>/dev/null && echo "  ok   server still running" || { echo "  FAIL server died"; ok=0; }
[ $ok = 1 ] && echo "result: PASS" || echo "result: FAIL"
[ $ok = 1 ]
