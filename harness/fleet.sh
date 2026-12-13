#!/bin/bash
# A server and 16 real clients in one process (q3fleet), on a virtual clock
# and a seeded lossy in-memory network (5% of packets lost, 1% duplicated,
# 40-70 ms each way): every client is the quake3 client with a null
# renderer, running the Rust cgame and ui, its input a seeded random walk.
# Each engine's per-frame state hash stream is folded into one hash; the
# same run twice must give the same hashes (each engine's, and the lot at
# the end of every simulated second), all 16 clients must enter the game,
# and a run on the pak's QVMs (game, cgame, ui) instead of the Rust modules
# must give the same hashes: the lockstep of lockstep.sh, with 16 real
# clients on a lossy network. Last, the engines are values: one short run on
# threads of their own and one with all 17 on a single thread, each taking
# its turn (-one-thread), must give the same hashes.
# Then every engine is copied mid-match and the stretch replayed from the copies (native, QVM game, QVM cgame/ui, QVM all): the same
# hash; and a fork fed other input must part from it.
# usage: fleet.sh BUILD
#
# Per map it plays 16 s of connecting and Q3H_FLEET_SECONDS (default 120) of
# play, at about 8x real time. Q3H_FLEET_FULL=1 plays the 10 simulated minutes
# the plan names per map (about 3 minutes a run, twice: one map, by default
# q3dm17, to stay within a job's 10 minutes). Q3H_FLEET_MAPS names the maps
# (default q3dm1 q3dm7 q3ctf1; under Q3H_GAME=missionpack, mpq3ctf1 mpteam1). Q3H_FLEET_SEED
# changes the seed; Q3H_FLEET_VM=qvm makes the two reruns QVM runs too.
. "$(dirname "$0")/common.sh"
BUILD=${1:?usage: fleet.sh BUILD}
FLEET=$Q3H_ROOT/build/$BUILD/q3fleet
[ -e "$FLEET" ] || { echo "missing $FLEET" >&2; exit 2; }
q3h_basepath
if [ "$Q3H_GAME" = missionpack ]; then
	MAPS=${Q3H_FLEET_MAPS:-mpq3ctf1 mpteam1}
else
	MAPS=${Q3H_FLEET_MAPS:-q3dm1 q3dm7 q3ctf1}
fi
SECS=${Q3H_FLEET_SECONDS:-120}
if [ -n "${Q3H_FLEET_FULL:-}" ]; then
	SECS=600
	MAPS=${Q3H_FLEET_MAPS:-q3dm17}
	[ "$Q3H_GAME" = baseq3 ] || MAPS=${Q3H_FLEET_MAPS:-mpq3ctf1}
fi
SEED=${Q3H_FLEET_SEED:-1}
EXTRA=()
[ "${Q3H_FLEET_VM:-}" != qvm ] || EXTRA+=(-qvm)
fail=0
O=$(q3h_fresh_home fleet)
rmdir "$O/home"
for map in $MAPS; do
	rm -rf "$O/c"
	for run in a b; do
		rm -rf "$O/$run"
		start=$SECONDS
		"$FLEET" -basepath "$Q3H_BASEPATH" -home "$O/$run" -game "$Q3H_GAME" -map "$map" -clients 16 \
			-seconds "$SECS" -seed "$SEED" "${EXTRA[@]}" >"$O/$map-$run.out" 2>"$O/$map-$run.err" || {
			echo "fleet: $map: FAIL (run $run)"
			tail -5 "$O/$map-$run.err"
			fail=1
			continue 2
		}
		echo "fleet: run $run: $(head -1 "$O/$map-$run.out") ($((SECONDS - start)) s)"
	done
	if ! cmp -s "$O/$map-a.out" "$O/$map-b.out"; then
		echo "fleet: $map: FAIL (two runs differ; first difference:)"
		diff "$O/$map-a.out" "$O/$map-b.out" | head -4
		fail=1
	elif [ -n "${Q3H_FLEET_FULL:-}" ]; then
		echo "fleet: $map: PASS (ten simulated minutes, $(grep '^fleet-hash' "$O/$map-a.out" | cut -d' ' -f3); the QVM run is for the short runs)"
	elif ! "$FLEET" -basepath "$Q3H_BASEPATH" -home "$O/c" -game "$Q3H_GAME" -map "$map" -clients 16 \
		-seconds "$SECS" -seed "$SEED" -qvm >"$O/$map-c.out" 2>"$O/$map-c.err"; then
		echo "fleet: $map: FAIL (QVM run)"
		tail -5 "$O/$map-c.err"
		fail=1
	elif ! cmp -s <(grep -E '^fleet-(engine|second|hash)' "$O/$map-a.out") <(grep -E '^fleet-(engine|second|hash)' "$O/$map-c.out"); then
		echo "fleet: $map: FAIL (the QVMs and the Rust modules differ; first difference:)"
		diff <(grep -E '^fleet-(engine|second|hash)' "$O/$map-a.out") <(grep -E '^fleet-(engine|second|hash)' "$O/$map-c.out") | head -4
		fail=1
	elif grep -q '^fleet-error' "$O/$map-a.out"; then
		echo "fleet: $map: FAIL (an engine printed an error)"
		grep '^fleet-error' "$O/$map-a.out" | head -5
		fail=1
	else
		echo "fleet: $map: PASS ($(grep -c '^fleet-second' "$O/$map-a.out") hash seconds, $(grep '^fleet-hash' "$O/$map-a.out" | cut -d' ' -f3), same on the QVMs)"
	fi
done
# one thread, in turn, against a thread each
rm -rf "$O/t" "$O/o"
map=${MAPS%% *}
ONE_SECS=${Q3H_FLEET_ONE_SECONDS:-20}
if ! "$FLEET" -basepath "$Q3H_BASEPATH" -home "$O/t" -game "$Q3H_GAME" -map "$map" -clients 16 -seconds "$ONE_SECS" -seed "$SEED" "${EXTRA[@]}" >"$O/one-t.out" 2>"$O/one-t.err" ||
	! "$FLEET" -basepath "$Q3H_BASEPATH" -home "$O/o" -game "$Q3H_GAME" -map "$map" -clients 16 -seconds "$ONE_SECS" -seed "$SEED" "${EXTRA[@]}" -one-thread >"$O/one-o.out" 2>"$O/one-o.err"; then
	echo "fleet: one thread: FAIL (a run failed)"
	tail -5 "$O/one-t.err" "$O/one-o.err"
	fail=1
elif ! cmp -s "$O/one-t.out" "$O/one-o.out"; then
	echo "fleet: one thread: FAIL (differs from a thread each; first difference:)"
	diff "$O/one-t.out" "$O/one-o.out" | head -4
	fail=1
else
	echo "fleet: one thread: PASS ($map, $ONE_SECS s: 17 engines in turn on one thread, same hashes as a thread each)"
fi
# rewind: every engine copied mid-match, the stretch played again from the
# copies, on the Rust modules, on the QVMs, and mixed: the same combined
# hash. A fork fed other input (reseeded pilots) must part from it.
RW_CLIENTS=${Q3H_FLEET_REWIND_CLIENTS:-4}
RW_SECS=${Q3H_FLEET_REWIND_SECONDS:-8}
rwhash() { grep "^fleet-$1 " "$2" | cut -d' ' -f3; }
for mode in native qvm qvm-game qvm-client; do
	case $mode in
	native) flags=() ;;
	qvm) flags=(-qvm) ;;
	qvm-game) flags=(-qvm-game) ;;
	qvm-client) flags=(-qvm-client) ;;
	esac
	rm -rf "$O/r" "$O/f"
	if ! "$FLEET" -basepath "$Q3H_BASEPATH" -home "$O/r" -game "$Q3H_GAME" -map "$map" -clients "$RW_CLIENTS" -seconds "$RW_SECS" -seed "$SEED" \
		"${flags[@]}" -rewind-at 3 >"$O/rw-$mode.out" 2>"$O/rw-$mode.err"; then
		echo "fleet: rewind $mode: FAIL (the run failed)"
		tail -5 "$O/rw-$mode.err"
		fail=1
	elif [ "$(rwhash first-pass "$O/rw-$mode.out")" != "$(rwhash hash "$O/rw-$mode.out")" ]; then
		echo "fleet: rewind $mode: FAIL (the second pass over the copies differs from the first: $(rwhash first-pass "$O/rw-$mode.out") then $(rwhash hash "$O/rw-$mode.out"))"
		fail=1
	elif ! "$FLEET" -basepath "$Q3H_BASEPATH" -home "$O/f" -game "$Q3H_GAME" -map "$map" -clients "$RW_CLIENTS" -seconds "$RW_SECS" -seed "$SEED" \
		"${flags[@]}" -rewind-at 3 -rewind-seed 77 >"$O/fork-$mode.out" 2>"$O/fork-$mode.err"; then
		echo "fleet: fork $mode: FAIL (the run failed)"
		tail -5 "$O/fork-$mode.err"
		fail=1
	elif [ "$(rwhash first-pass "$O/fork-$mode.out")" != "$(rwhash first-pass "$O/rw-$mode.out")" ] ||
		[ "$(rwhash hash "$O/fork-$mode.out")" = "$(rwhash first-pass "$O/fork-$mode.out")" ]; then
		echo "fleet: fork $mode: FAIL (the fork fed other input did not part from the first pass, or the first pass moved)"
		fail=1
	else
		echo "fleet: rewind $mode: PASS ($map, $RW_CLIENTS clients: the same hash from copies, $(rwhash hash "$O/rw-$mode.out"); a fork fed other input parts)"
	fi
done
[ "$fail" = 0 ] && echo "== fleet $BUILD: PASS" || { echo "== fleet $BUILD: FAIL"; exit 1; }
