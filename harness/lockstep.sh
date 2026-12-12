#!/bin/bash
# Lockstep differential: the QVM and the Rust module run the same calls, and
# every entity, player state and (for the cgame) refdef, scene entity, poly
# and light must come out the same after each frame.
# usage: lockstep.sh BUILD [game|cgame|self [NAME]]   (default: all three; NAME
# runs only the scene or match whose name contains it)
#
# game: q3sim (the dedicated server on a virtual clock, so a run is a
#   function of its arguments) plays a bot match on each map below, twice:
#   vm_game 2 (the pak's QVM) and vm_game 0 (ours). `com_statehash 1` prints
#   a hash of the server's whole state per frame; the two streams must be
#   equal. If not, both are run again, as far as the first frame that
#   differs, with `com_statehash 3`, which prints `statetrace` (each trace the
#   game or the bots asked for, with its answer) and, per frame,
#   `statedelta FRAME server PATH = VALUE` for each field that changed
#   (entityState_t, entityShared_t, playerState_t, configstrings, each
#   client's slot); the first line that differs is reported by name.
# cgame: a client on Xvfb records a local bot match and golden's demo with
#   the QVM cgame (journal 1), then replays the journal twice, with the QVM
#   cgame and the Rust one (journal 2 gives both the same clock, input and
#   server), so the same frames reach each. The client hash covers the
#   snapshot, the usercmds, the connection, and what the cgame passed to the
#   renderer: every shader/model/skin registration, refdef, entity, poly
#   and light, in order, with handles by name. (The cgame's prediction shows
#   in the refdef's origin.) A difference is named as above, `client PATH`.
# self: the same differential on a deliberately different Rust game
#   (g_gravity set to 801 against 800 once the match runs) must be found and named, so the check
#   itself is checked.
# Q3H_GAME=missionpack runs Team Arena's maps and game types instead.
# Under Q3H_NATIVE, the client keeps ui and game native.
. "$(dirname "$0")/common.sh"
BUILD=${1:?usage: lockstep.sh BUILD [game|cgame|self [NAME]]}
WHAT=${2:-all}
ONLY=${3:-}
case $WHAT in all | game | cgame | self) ;; *) echo "usage: lockstep.sh BUILD [game|cgame|self]" >&2; exit 2 ;; esac
SECS=${Q3H_LOCKSTEP_SECS:-90}
fail=0
ok() { echo "lockstep: $1: PASS"; }
# Differences listed in TODO.md: reported, but they do not fail the script;
# one that stops differing does, so the entry gets removed
KNOWN=" game q3ctf1-ctf "
bad() {
	local n=$1
	shift
	if [[ $KNOWN == *" $n "* ]]; then
		echo "lockstep: $n: KNOWN DEVIATION (TODO.md)"
	else
		echo "lockstep: $n: FAIL"
		fail=1
	fi
	printf '    %s\n' "$@"
}

# hashes LOG -> the frame and both hashes of each statehash line (not the
# time, which is the wall clock's outside q3sim)
hashes() { { grep -a '^statehash ' "$1" | cut -d' ' -f2,4,5; } 2>/dev/null; }
hashes_t() { { grep -a '^statehash ' "$1" | cut -d' ' -f3; } 2>/dev/null; }
# the stream to compare: statetrace and statedelta lines. A botlib call keeps
# only its name and result (its arguments include out-parameters, which hold
# garbage in a QVM's memory), except the EA_ calls, whose arguments are the
# bot's input
deltas() {
	grep -a '^state\(delta\|trace\) ' "$1" |
		sed -E '/^statetrace bot EA_/! s/^(statetrace bot [A-Za-z_0-9]+) .*(-> .*)$/\1 \2/'
}
# first_diff A B -> the first line each stream differs by (A's, then B's)
first_diff() {
	{ diff <(deltas "$1") <(deltas "$2") || true; } 2>/dev/null |
		awk '/^[0-9]/ {h++; next} h > 1 || n >= 6 {exit}
			/^</ {sub(/^< /, "    qvm:    "); print substr($0, 1, 220); n++}
			/^>/ {sub(/^> /, "    native: "); print substr($0, 1, 220); n++}'
}

# ---- game
game_match() { # NAME MAP GAMETYPE BOT...: bots are "NAME SKILL [TEAM]"
	local name=$1 map=$2 gt=$3
	shift 3
	[[ $name == *$ONLY* ]] || return 0
	local O=$Q3H_OUT/lockstep-$name script ms=1000 vm b
	rm -rf "$O"
	mkdir -p "$O"
	script=$O/script.txt
	: >"$script"
	for b in "$@"; do
		echo "$ms addbot $b" >>"$script"
		ms=$((ms + 500))
	done
	echo "$((SECS * 1000)) quit" >>"$script"
	for vm in 2 0; do
		mkdir -p "$O/h$vm"
		( cd "$BASE" && "$SIM" -echo -script "$script" +set fs_basepath "$BASE" +set fs_homepath "$O/h$vm" \
			"${GAMEARGS[@]}" +set vm_game "$vm" +set com_statehash 1 +set bot_enable 1 +set sv_pure 0 \
			+set g_doWarmup 0 +set g_gametype "$gt" +set timelimit 0 +set fraglimit 0 +set capturelimit 0 \
			+map "$map" ) >"$O/vm$vm.log" 2>&1 </dev/null || { bad "$name" "q3sim vm_game $vm failed: see $O/vm$vm.log"; return; }
	done
	local n
	n=$(hashes "$O/vm2.log" | wc -l)
	[ "$n" -gt 100 ] || { bad "$name" "only $n frames in $O/vm2.log"; return; }
	if cmp -s <(hashes "$O/vm2.log") <(hashes "$O/vm0.log"); then
		ok "game $name ($n frames)"
		[[ $KNOWN != *" game $name "* ]] || { echo "    listed in TODO.md as a deviation, but it no longer differs: remove it"; fail=1; }
		return
	fi
	# the dumps only as far as the first frame that differs
	local at t
	at=$(cmp <(hashes "$O/vm2.log") <(hashes "$O/vm0.log") | sed 's/.* line //')
	t=$(hashes_t "$O/vm2.log" | sed -n "${at}p")
	sed -i '$d' "$script"
	echo "$((t + 60)) quit" >>"$script"
	for vm in 2 0; do
		mkdir -p "$O/d$vm"
		( cd "$BASE" && "$SIM" -echo -script "$script" +set fs_basepath "$BASE" +set fs_homepath "$O/d$vm" \
			"${GAMEARGS[@]}" +set vm_game "$vm" +set com_statehash 3 +set bot_enable 1 +set sv_pure 0 \
			+set g_doWarmup 0 +set g_gametype "$gt" +set timelimit 0 +set fraglimit 0 +set capturelimit 0 \
			+map "$map" ) >"$O/dump$vm.log" 2>&1 </dev/null
	done
	local d
	d=$(first_diff "$O/dump2.log" "$O/dump0.log")
	mapfile -t lines <<<"${d:-    (the dumps are equal: the difference is in state they do not name; see $O/vm*.log)}"
	bad "game $name" "first differing field, QVM against native (logs in $O):" "${lines[@]}"
}

run_game() {
	q3h_server "$BUILD"
	BASE=$Q3H_BASE
	SIM=$Q3H_ROOT/build/$BUILD/q3sim
	[ -e "$SIM" ] || { echo "missing $SIM" >&2; exit 2; }
	GAMEARGS=()
	[ "$Q3H_GAME" = baseq3 ] || GAMEARGS=(+set fs_game "$Q3H_GAME")
	local R="sarge 4 red" B="doom 4 blue" R2="major 3 red" B2="visor 3 blue"
	if [ "$Q3H_GAME" = baseq3 ]; then
		game_match q3dm1-ffa q3dm1 0 "sarge 4" "doom 4" "major 3" "grunt 2"
		game_match q3dm7-ffa q3dm7 0 "sarge 4" "doom 4" "major 3" "visor 3" "anarki 2"
		game_match q3dm17-ffa q3dm17 0 "sarge 5" "doom 3" "xaero 4" "hunter 1"
		game_match q3dm3-ffa q3dm3 0 "orbb 4" "crash 4" "klesk 4"
		game_match q3tourney2-duel q3tourney2 1 "sarge 4" "doom 4"
		game_match q3dm6-tdm q3dm6 3 "$R" "$B" "$R2" "$B2"
		game_match q3ctf1-ctf q3ctf1 4 "$R" "$B" "$R2" "$B2" "anarki 2 red"
		game_match q3ctf4-ctf q3ctf4 4 "$R" "$B" "$R2" "$B2" "grunt 3 blue"
	else
		game_match mpteam1-ctf mpteam1 4 "$R" "$B" "$R2" "$B2"
		game_match mpteam2-1fctf mpteam2 5 "$R" "$B" "$R2" "$B2"
		game_match mpteam1-overload mpteam1 6 "$R" "$B" "$R2" "$B2"
		game_match mpteam1-harvester mpteam1 7 "$R" "$B" "$R2" "$B2"
		game_match mpq3ctf1-tdm mpq3ctf1 3 "$R" "$B" "$R2" "$B2"
		game_match mptourney1-duel mptourney1 1 "sarge 4" "doom 4"
		game_match mpterra1-ffa mpterra1 0 "sarge 4" "doom 4" "major 3" "grunt 2"
	fi
}

# ---- cgame
# client_run NAME CGAME JOURNAL STATEHASH FROM ARGS...: FROM is a recorded
# run's name to replay (its home directory is copied), or - to record
client_run() {
	local name=$1 cgame=$2 jr=$3 sh=$4 from=$5 mods="ui game"
	shift 5
	[ "$cgame" = 0 ] && mods="ui cgame game"
	local O=$Q3H_OUT/lockstep-$name
	rm -rf "$O"
	if [ "$from" = - ]; then mkdir -p "$O"; else cp -r "$Q3H_OUT/lockstep-$from" "$O"; fi
	( export Q3H_NATIVE="$mods"; q3h_client "$BUILD"
	  cd "$Q3H_BASE" && timeout -k 5 300 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" +set fs_homepath "$O" \
		"${Q3H_CLIENT_CVARS[@]}" +set journal "$jr" +set com_statehash "$sh" "$@" ) >"$O.log" 2>&1 </dev/null
}

cgame_scene() { # NAME ARGS...
	local name=$1
	shift
	[[ $name == *$ONLY* ]] || return 0
	client_run "$name-rec" 2 1 1 - "$@"
	local n
	n=$(hashes "$Q3H_OUT/lockstep-$name-rec.log" | wc -l)
	[ "$n" -gt 100 ] || { bad "cgame $name" "only $n frames in lockstep-$name-rec.log"; return; }
	client_run "$name-qvm" 2 2 1 "$name-rec" "$@"
	client_run "$name-rust" 0 2 1 "$name-rec" "$@"
	local L=$Q3H_OUT/lockstep-$name
	cmp -s <(hashes "$L-rec.log") <(hashes "$L-qvm.log") || { bad "cgame $name" "the QVM replay is not the recording (see replay.sh)"; return; }
	if cmp -s <(hashes "$L-qvm.log") <(hashes "$L-rust.log"); then
		ok "cgame $name ($n frames)"
		return
	fi
	client_run "$name-qvm" 2 2 2 "$name-rec" "$@"
	client_run "$name-rust" 0 2 2 "$name-rec" "$@"
	local d
	d=$(first_diff "$L-qvm.log" "$L-rust.log")
	mapfile -t lines <<<"${d:-    (the dumps are equal: the difference is in state they do not name)}"
	bad "cgame $name" "first differing field, QVM cgame against Rust (logs $L-*.log):" "${lines[@]}"
}

run_cgame() {
	trap q3h_cleanup EXIT
	q3h_display
	local bots="+addbot sarge 4 +addbot doom 4 +addbot major 3"
	local common="+set fixedtime 50 +set bot_enable 1 +set g_doWarmup 0 +set sv_pure 0"
	if [ "$Q3H_GAME" = baseq3 ]; then
		cgame_scene demo +set nextdemo quit +demo four
		cgame_scene q3dm17 $common +devmap q3dm17 +wait 20 $bots +wait 1500 +quit
		cgame_scene q3ctf1 $common +set g_gametype 4 +devmap q3ctf1 +wait 20 +addbot sarge 4 red +addbot doom 4 blue +addbot major 3 blue +wait 1500 +quit
	else
		cgame_scene mpteam1 $common +set g_gametype 4 +devmap mpteam1 +wait 20 +addbot sarge 4 red +addbot doom 4 blue +addbot major 3 blue +wait 1500 +quit
		cgame_scene mpteam2 $common +set g_gametype 6 +devmap mpteam2 +wait 20 +addbot sarge 4 red +addbot doom 4 blue +wait 1500 +quit
	fi
}

# ---- self: a Rust game that is not the QVM's must be caught and named
run_self() {
	q3h_server "$BUILD"
	local BASE=$Q3H_BASE SIM=$Q3H_ROOT/build/$BUILD/q3sim O=$Q3H_OUT/lockstep-self vm
	rm -rf "$O"
	mkdir -p "$O"
	printf '1000 addbot sarge 4\n1000 addbot doom 4\n20000 quit\n' >"$O/script.txt"
	local gt=(); [ "$Q3H_GAME" = baseq3 ] || gt=(+set fs_game "$Q3H_GAME")
	local map=q3dm7; [ "$Q3H_GAME" = baseq3 ] || map=mpteam1
	for vm in 2 0; do
		mkdir -p "$O/h$vm"
		{ cat "$O/script.txt"; echo "3000 set g_gravity $((vm == 2 ? 800 : 801))"; } | sort -n >"$O/script$vm.txt"
		( cd "$BASE" && "$SIM" -echo -script "$O/script$vm.txt" +set fs_basepath "$BASE" +set fs_homepath "$O/h$vm" \
			"${gt[@]}" +set vm_game "$vm" +set com_statehash 2 +set bot_enable 1 +set sv_pure 0 +set g_doWarmup 0 \
			+map "$map" ) >"$O/vm$vm.log" 2>&1 </dev/null
	done
	local d
	d=$(first_diff "$O/vm2.log" "$O/vm0.log")
	if grep -q 'gravity' <<<"$d"; then
		ok "self: a different g_gravity is named ($(grep -m1 native <<<"$d" | sed 's/^ *//'))"
	else
		bad "self" "the differential did not name the gravity difference: ${d:-nothing}"
	fi
}

case $WHAT in all | game) run_game ;; esac
case $WHAT in all | self) run_self ;; esac
case $WHAT in all | cgame) run_cgame ;; esac
echo "== lockstep $BUILD: $([ $fail = 0 ] && echo PASS || echo FAIL)"
exit $fail
