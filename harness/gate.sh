#!/bin/bash
# Run the whole harness for BUILD against the 1.32c reference captures
# (ref-a, maps-ref; create them first, see README.md).
# usage: gate.sh BUILD
# The GPU timedemo opens one window on the desktop for about 2 seconds;
# Q3H_NO_DESKTOP=1 skips it, so everything runs on Xvfb.
H=$(dirname "$0")
B=$1
rc=0
step() { echo "== $*"; "$@" || rc=1; }
step "$H/avidemo.sh" "$B" "$B-avidemo"
step "$H/compare.sh" ref-a "$B-avidemo"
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
