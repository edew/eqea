#!/bin/bash
# The wire oracle: the snapshot stream of the real 1.32 q3ded against ours.
# usage: wire.sh BUILD [MAP...]   (default: q3dm1 q3dm7 q3dm17 q3ctf1, or under
# Q3H_GAME=missionpack mpteam1 mpq3ctf1 mpteam2)
#
# For each server (1.32's q3ded; BUILD's q3ded on the pak's QVM; BUILD's with
# the native game) a client of BUILD joins as a spectator and `record`s a
# demo: the server messages as they came off the wire, huffman-coded
# snapshots delta-compressed against whatever the client had acknowledged.
# The servers run the same map with the same bots, and the game's time is
# the server's frame count (50 ms steps), so the same server time is the
# same game state however long the client took to join. `q3wire diff`
# decodes both demos and compares, at each server time both hold, every
# field of every entity state (the recording client's own excluded), and
# the configstrings and baselines of the gamestate; it names the first
# difference and counts the rest by field.
# The reference has no wall-clock dependence the game can see, but a bot's
# think time is the server's: the streams must agree whatever the machine's
# speed. Needs `cargo xtask dist BUILD`, the reference binaries (README) and Xvfb.
. "$(dirname "$0")/common.sh"
BUILD=${1:?usage: wire.sh BUILD [MAP]}
shift
if [ "$Q3H_GAME" = baseq3 ]; then
	MAPS=(q3dm1 q3dm7 q3dm17 q3ctf1)
	BOTS=(+addbot sarge 4 +addbot doom 4 +addbot major 3 +addbot visor 3)
else
	MAPS=(mpteam1 mpq3ctf1 mpteam2)
	BOTS=(+addbot sarge 4 red +addbot doom 4 red +addbot major 3 blue +addbot visor 3 blue)
fi
[ $# = 0 ] || MAPS=("$@")
# The game seeds its random numbers from the clock when it starts (id's
# GAME_INIT randomSeed), so a match with bots cannot agree between two runs of
# anything, 1.32 included: bots, spawn points, spreads. Q3H_WIRE_BOTS=1 runs
# it anyway and reports (the first frames agree); the default is a map
# with nobody on it, where movers, items, pads and teleporters are
# all deterministic and must agree to the bit.
[ "${Q3H_WIRE_BOTS:-0}" = 1 ] || BOTS=()
WIRE=$Q3H_ROOT/build/$BUILD/q3wire
[ -x "$WIRE" ] || { echo "missing $WIRE (cargo xtask dist $BUILD)" >&2; exit 2; }
PORT=${Q3H_PORT:-$Q3H_PORT_SERVER}
SRVPID=
cleanup() {
	[ -n "$SRVPID" ] && kill "$SRVPID" 2>/dev/null || true
	q3h_cleanup
}
trap cleanup EXIT
q3h_display
fail=0

# capture NAME SERVERBUILD [native]: the demo is $Q3H_OUT/wire-NAME/client/GAME/demos/wire.dm_68
capture() {
	local name=$1 sb=$2 native=${3:-}
	local O=$Q3H_OUT/wire-$name
	rm -rf "$O"
	mkdir -p "$O/server" "$O/client"
	Q3H_NATIVE=$native q3h_server "$sb"
	( cd "$Q3H_BASE" && exec timeout -k 5 120 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" \
		+set fs_homepath "$O/server" +set logfile 2 +set dedicated 1 +set sv_pure 0 \
		+set net_port "$PORT" +set vm_game "$Q3H_VM_GAME" +set bot_enable 1 \
		"${MODE[@]}" +set timelimit 0 +set fraglimit 0 +set capturelimit 0 +set g_doWarmup 0 \
		+map "$MAP" "${BOTS[@]}" ) </dev/null >"$O/server/stdout.log" 2>&1 &
	SRVPID=$!
	local SL=$O/server/$Q3H_GAME/qconsole.log i
	for i in $(seq 100); do
		grep -aq 'entered the game' "$SL" 2>/dev/null && break
		[ ${#BOTS[@]} = 0 ] && grep -aq 'gamename: ' "$SL" 2>/dev/null && break
		sleep 0.1
	done
	Q3H_NATIVE= q3h_client "$BUILD"
	( cd "$Q3H_BASE" && timeout -k 5 120 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" \
		+set fs_homepath "$O/client" "${Q3H_CLIENT_CVARS[@]}" +set name wireclient \
		+set net_port "$((PORT + 10))" +set cl_timeNudge 0 \
		+connect "localhost:$PORT" +wait 300 +team spectator +wait 100 +record wire +wait 1000 +stop +quit \
		) >"$O/client/stdout.log" 2>&1 || true
	kill "$SRVPID" 2>/dev/null || true
	wait "$SRVPID" 2>/dev/null || true
	SRVPID=
	DEMO=$O/client/$Q3H_GAME/demos/wire.dm_68
	[ -s "$DEMO" ] || { echo "wire: $name: no demo ($O/client/stdout.log)" >&2; return 1; }
}

# Differences listed in TODO.md: reported, not failures; one that goes away
# is, so the entry gets removed. (q3dm1: an item's dropped-to-floor position
# is one float ulp off, 1.32's x87 against our SSE.)
KNOWN=" q3dm1 "
compare() { # NAME REFDEMO DEMO
	echo "== wire: 1.32 q3ded against $1 on $MAP"
	if "$WIRE" diff "$2" "$3"; then
		if [[ $KNOWN == *" $MAP "* ]]; then echo "wire: $1: FAIL (listed in TODO.md as a deviation, but identical now: remove it)"; fail=1
		else echo "wire: $1: PASS"; fi
	elif [[ $KNOWN == *" $MAP "* && $Q3H_GAME = baseq3 ]]; then echo "wire: $1: KNOWN DEVIATION (TODO.md)"
	else echo "wire: $1: FAIL"; fail=1; fi
}

for MAP in "${MAPS[@]}"; do
	# a team map is played as CTF where it has flags, the rest as free for all
	MODE=(+set g_gametype 0)
	case $MAP in *ctf*) MODE=(+set g_gametype 4) ;; mpteam*) MODE=(+set g_gametype 4) ;; esac
	capture ref ref || exit 2
	REFDEMO=$DEMO
	capture ours-qvm "$BUILD" || exit 2
	compare "$BUILD q3ded (QVM game)" "$REFDEMO" "$DEMO"
	capture ours-native "$BUILD" game || exit 2
	compare "$BUILD q3ded (native game)" "$REFDEMO" "$DEMO"
done
echo "== wire $BUILD: $([ $fail = 0 ] && echo PASS || echo FAIL)"
exit $fail
