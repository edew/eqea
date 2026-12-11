#!/bin/bash
# Load every shipped map with +map, let the client enter the game, then quit.
# Under Q3H_GAME=missionpack, every Team Arena map, in Team Arena.
# usage: maps.sh BUILD RUNNAME [REFRUN]
# Writes RUNNAME/summary.txt: per map, PASS/FAIL and every warning/error line.
# With REFRUN, the build must also print exactly the reference's warning lines.
. "$(dirname "$0")/common.sh"
BUILD=$1 RUN=$2 REFRUN=${3:-}
q3h_client "$BUILD"
O=$(q3h_fresh_home "$RUN")
rmdir "$O/home"
trap q3h_cleanup EXIT
q3h_display
# Every map in the shipped paks (later paks override earlier ones by name);
# for missionpack, every map in Team Arena's paks.
PAKDIR=$Q3H_PAKS
[ "$Q3H_GAME" = baseq3 ] || PAKDIR=$Q3H_BASE/$Q3H_GAME
MAPS=$(python3 -I -c '
import zipfile, glob, sys
s = set()
for p in glob.glob(sys.argv[1] + "/pak?.pk3"):
    for n in zipfile.ZipFile(p).namelist():
        if n.lower().startswith("maps/") and n.lower().endswith(".bsp"):
            s.add(n[5:-4])
print("\n".join(sorted(s)))' "$PAKDIR")
PAT='loaded maps/.*aas|warning|error|couldn.t|can.t|failed|not found|missing|overflow|exceeded|^\^1'
cd "$Q3H_BASE"
# one map: its summary lines in $O/$m/summary.txt; SLOT picks its UDP port
map1() { # MAP SLOT
	local m=$1 H=$O/$1 rc st L
	mkdir -p "$H"
	set +e
	timeout -k 5 120 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" +set fs_homepath "$H" \
		"${Q3H_CLIENT_CVARS[@]}" +set net_port "$((Q3H_PORT_CLIENT + $2))" \
		+map "$m" +wait 200 +quit >"$H/stdout.log" 2>&1
	rc=$?
	set -e
	L=$H/$Q3H_GAME/qconsole.log
	st=PASS
	[ "$rc" = 0 ] || st="FAIL(exit $rc)"
	grep -aq 'CL_InitCGame' "$L" 2>/dev/null || st="FAIL(no cgame)"
	grep -aq "entered the game" "$L" 2>/dev/null || st="FAIL(not in game)"
	{
		echo "$m $st"
		# the Vulkan backend's own lines are checked by q3h_vkcheck, not compared
		q3h_vkcheck "$H/stdout.log" require >"$H/vkcheck.txt" || echo "$m FAIL(vulkan validation)"
		grep -av '^q3vk: \|^VK VALIDATION ERROR\|^VK validation warning' "$L" 2>/dev/null |
			grep -aiE "$PAT" | sed "s/^/  /" || true
	} >"$H/summary.txt"
}
# Q3H_JOBS maps at once (default 8: each lavapipe client uses several cores),
# each in slot 0..Q3H_JOBS-1 with its own port; the summary keeps map order.
J=${Q3H_JOBS:-8}
[ "$J" -ge 1 ] && [ "$J" -le 10 ] || { echo "maps.sh: Q3H_JOBS is 1 to 10" >&2; exit 2; }
declare -A slotpid=()
for m in $MAPS; do
	while :; do
		for ((s = 0; s < J; s++)); do
			p=${slotpid[$s]:-}
			{ [ -z "$p" ] || ! kill -0 "$p" 2>/dev/null; } && break 2
		done
		wait -n "${slotpid[@]}" || true
	done
	map1 "$m" "$s" &
	slotpid[$s]=$!
done
# not a bare wait: Xvfb is a child too
for p in "${slotpid[@]}"; do wait "$p" || true; done
fail=0
for m in $MAPS; do
	cat "$O/$m/summary.txt" 2>/dev/null || echo "$m FAIL(no summary)"
done >"$O/summary.txt"
grep -v '^  ' "$O/summary.txt" | grep -q ' FAIL' && fail=1
grep -v '^  ' "$O/summary.txt" | sort | uniq -c -f1 | sed 's/^ */  /' | awk '{print "  "$1, $3}' | sort -u
echo "maps $BUILD -> $RUN: $(grep -c ' PASS$' "$O/summary.txt") of $(grep -vc '^  ' "$O/summary.txt") loaded"
if [ -n "$REFRUN" ]; then
	if diff -u "$Q3H_OUT/$REFRUN/summary.txt" "$O/summary.txt" >"$O/diff-$REFRUN.txt"; then
		echo "warnings/errors: identical to $REFRUN"
	else
		echo "warnings/errors differ from $REFRUN: see $O/diff-$REFRUN.txt"
		fail=1
	fi
fi
exit $fail
