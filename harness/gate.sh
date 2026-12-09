#!/bin/bash
# Run the whole harness for BUILD against the 1.32c reference captures
# (ref-a, maps-ref; create them first, see README.md).
# usage: gate.sh BUILD
# The GPU timedemo opens one window on the desktop for about 2 seconds;
# Q3H_NO_DESKTOP=1 skips it, so everything runs on Xvfb.
H=$(dirname "$0")
B=$1
# the gate's captures (four.dm_68, maps-ref, the download mod) are baseq3's;
# for Team Arena run botmatch.sh and maps.sh (README.md)
[ "${Q3H_GAME:-baseq3}" = baseq3 ] || { echo "gate.sh: baseq3 only (Q3H_GAME=$Q3H_GAME)" >&2; exit 2; }
rc=0
step() { echo "== $*"; "$@" || rc=1; }
case " ${Q3H_NATIVE:-} " in
*" cgame "*)
	# A native cgame draws the demo differently from the QVM (595 of 630
	# frames below 50 dB, min 13.8: native float math and libm against the
	# QVM's), the C one and the Rust one alike. So: the engine against
	# ref-a with the QVM cgame, and the native cgame against ref-a-cnative,
	# id's C cgame built as a native module on our engine (README.md).
	Q3H_NATIVE=$(echo " $Q3H_NATIVE " | sed 's/ cgame / /') step "$H/avidemo.sh" "$B" "$B-avidemo-qvmcgame"
	step "$H/compare.sh" ref-a "$B-avidemo-qvmcgame"
	step "$H/avidemo.sh" "$B" "$B-avidemo"
	step "$H/compare.sh" "${Q3H_REF_CNATIVE:-ref-a-cnative}" "$B-avidemo"
	;;
*)
	step "$H/avidemo.sh" "$B" "$B-avidemo"
	step "$H/compare.sh" ref-a "$B-avidemo"
	;;
esac
step "$H/timedemo.sh" "$B" "$B-timedemo-xvfb"
if [ "${Q3H_NO_DESKTOP:-0}" = 1 ]; then
	echo "== timedemo on the GPU: skipped (Q3H_NO_DESKTOP=1)"
else
	Q3H_DISPLAY=host step "$H/timedemo.sh" "$B" "$B-timedemo-gpu"
fi
step "$H/maps.sh" "$B" "$B-maps" maps-ref
step "$H/net.sh" "$B" ref "net-$B-server-ref-client"
step "$H/net.sh" ref "$B" "net-ref-server-$B-client"
step "$H/download.sh" "$B" "$B" "download-$B"
echo "== gate $B: $([ $rc = 0 ] && echo PASS || echo FAIL)"
exit $rc
