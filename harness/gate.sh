#!/bin/bash
# Run the whole harness for BUILD against the 1.32c reference captures
# (ref-a, maps-ref; create them first, see the top-level README.md).
# usage: gate.sh BUILD [quick]
# quick: the demo frames and both net.sh directions only (about 30 seconds),
# for iterating; run the whole gate before landing a change.
# The GPU timedemo opens one window on the desktop for about 2 seconds;
# Q3H_NO_DESKTOP=1 skips it, so everything runs on Xvfb.
H=$(dirname "$0")
B=$1 QUICK=${2:-}
case $QUICK in "" | quick) ;; *) echo "usage: gate.sh BUILD [quick]" >&2; exit 2 ;; esac
# the gate's captures (four.dm_68, maps-ref, the download mod) are baseq3's;
# for Team Arena run botmatch.sh and maps.sh (the top-level README.md)
[ "${Q3H_GAME:-baseq3}" = baseq3 ] || { echo "gate.sh: baseq3 only (Q3H_GAME=$Q3H_GAME)" >&2; exit 2; }
rc=0
step() { local t=$SECONDS; echo "== $*"; "$@" || rc=1; echo "   ($((SECONDS - t)) s)"; }
case " ${Q3H_NATIVE:-} " in
*" cgame "*)
	# The engine with the QVM cgame, then the Rust cgame, which computes
	# as the QVM does: its frames must be the QVM cgame's, bit for bit.
	Q3H_NATIVE=$(echo " $Q3H_NATIVE " | sed 's/ cgame / /') step "$H/avidemo.sh" "$B" "$B-avidemo-qvmcgame"
	step "$H/compare.sh" ref-a "$B-avidemo-qvmcgame"
	step "$H/avidemo.sh" "$B" "$B-avidemo"
	step "$H/compare.sh" ref-a "$B-avidemo"
	step "$H/compare.sh" "$B-avidemo-qvmcgame" "$B-avidemo" inf
	;;
*)
	step "$H/avidemo.sh" "$B" "$B-avidemo"
	step "$H/compare.sh" ref-a "$B-avidemo"
	;;
esac
step "$H/net.sh" "$B" ref "net-$B-server-ref-client"
step "$H/net.sh" ref "$B" "net-ref-server-$B-client"
if [ -z "$QUICK" ]; then
	step "$H/timedemo.sh" "$B" "$B-timedemo-xvfb"
	if [ "${Q3H_NO_DESKTOP:-0}" = 1 ]; then
		echo "== timedemo on the GPU: skipped (Q3H_NO_DESKTOP=1)"
	else
		Q3H_DISPLAY=host step "$H/timedemo.sh" "$B" "$B-timedemo-gpu"
	fi
	step "$H/maps.sh" "$B" "$B-maps" maps-ref
	step "$H/download.sh" "$B" "$B" "download-$B"
fi
echo "== gate $B${QUICK:+ (quick)}: $([ $rc = 0 ] && echo PASS || echo FAIL)"
exit $rc
