#!/bin/bash
# Capture four.dm_68 at fixed game-time steps with cl_avidemo.
# usage: avidemo.sh BUILD RUNNAME [FPS]
# Frames land in build/harness-out/RUNNAME/home/baseq3/screenshots/shotNNNN.tga;
# frame N is game time N/FPS seconds after the first snapshot in every build.
. "$(dirname "$0")/common.sh"
q3h_baseq3_only avidemo.sh
BUILD=$1 RUN=$2 FPS=${3:-10}
q3h_client "$BUILD"
H=$(q3h_fresh_home "$RUN")
trap q3h_cleanup EXIT
q3h_display
cd "$Q3H_BASE"
set +e
timeout -k 5 600 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" +set fs_homepath "$H/home" \
	"${Q3H_CLIENT_CVARS[@]}" ${Q3H_EXTRA:-} +set nextdemo quit +set cl_avidemo "$FPS" +demo four \
	>"$H/stdout.log" 2>&1
rc=$?
set -e
n=$(ls "$H/home/baseq3/screenshots" 2>/dev/null | wc -l)
echo "avidemo $BUILD -> $RUN: exit $rc, $n frames"
grep -m3 'GL_RENDERER' "$H/home/baseq3/qconsole.log" | tail -1 || true
vk=0
q3h_vkcheck "$H/stdout.log" require || vk=1
[ "$rc" = 0 ] && [ "$n" -gt 0 ] && [ $vk = 0 ]
