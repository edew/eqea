#!/bin/bash
# timedemo four.dm_68: frame count (must be 1260) and timing.
# usage: timedemo.sh BUILD RUNNAME
# Timing is only meaningful with Q3H_DISPLAY=host (the GPU); vblank_mode=0
# turns off Mesa's vsync so the number is not capped at the refresh rate.
. "$(dirname "$0")/common.sh"
q3h_baseq3_only timedemo.sh
BUILD=$1 RUN=$2
q3h_client "$BUILD"
H=$(q3h_fresh_home "$RUN")
trap q3h_cleanup EXIT
q3h_display
cd "$Q3H_BASE"
set +e
vblank_mode=0 timeout -k 5 300 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" +set fs_homepath "$H/home" \
	"${Q3H_CLIENT_CVARS[@]}" +set r_swapInterval 0 +set r_vkValidation 0 \
	+set nextdemo quit +timedemo 1 +demo four >"$H/stdout.log" 2>&1
rc=$?
set -e
line=$(grep -a 'frames,.*seconds' "$H/home/baseq3/qconsole.log" | tail -1)
r=$(grep -a -m3 'GL_RENDERER' "$H/home/baseq3/qconsole.log" | tail -1)
echo "timedemo $BUILD ($r): exit $rc: $line"
frames=${line%% frames*}
vk=0
q3h_vkcheck "$H/stdout.log" || vk=1
[ "$rc" = 0 ] && [ "$frames" = 1260 ] && [ $vk = 0 ]
