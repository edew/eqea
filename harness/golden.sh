#!/bin/bash
# Golden frames: this tree's own renderer output, kept as one hash per frame,
# so a change that must not move a pixel (a renderer refactor) can show that
# it does not. The 50 dB gate against 1.32 cannot: its margin is under 1 dB.
# usage: golden.sh BUILD [check|record] [SCENE...]
# Every scene below is a client run with Q3H_NATIVE="ui cgame game" that
# saves each frame with cl_avidemo. check (the default) hashes the frames and
# compares with harness/golden/SCENE.sha256; record rewrites those files.
# Each run's frames stay in build/harness-out/golden-SCENE, and record keeps
# a copy in golden-SCENE-rec, so a failed check also prints the PSNR of the
# frames that differ against the recorded ones. Naming scenes runs only those
# (record a new scene without rewriting the others).
. "$(dirname "$0")/common.sh"
q3h_baseq3_only golden.sh
BUILD=$1 MODE=${2:-check}
case $MODE in check | record) ;; *) echo "usage: golden.sh BUILD [check|record] [SCENE...]" >&2; exit 2 ;; esac
shift $(($# < 2 ? $# : 2))
ONLY=" $* "
export Q3H_NATIVE="ui cgame game"
G=$Q3H_ROOT/harness/golden
S=home/baseq3/screenshots
DEMO="+set nextdemo quit +demo four"
# fixedtime steps the local server as cl_avidemo steps the client, so a map
# plays the same every run
MAP="+set fixedtime 100 +set cl_avidemo 10"
# name|arguments
SCENES=(
	"demo|+set cl_avidemo 10 $DEMO"
	"shadows|+set cg_shadows 2 +set cl_avidemo 2 $DEMO"
	"fastsky|+set r_fastsky 1 +set cl_avidemo 2 $DEMO"
	"nomultitexture|+set r_ext_multitexture 0 +set cl_avidemo 2 $DEMO"
	"vertexlight|+set r_vertexlight 1 +set cl_avidemo 2 $DEMO"
	# a mirror (q3dm0's, from the spawn point facing it)
	"mirror|$MAP +devmap q3dm0 +wait 20 +setviewpos -1150 -1180 30 270 +wait 30 +quit"
	"showtris|$MAP +set r_showtris 1 +set r_shownormals 1 +devmap q3dm17 +wait 60 +quit"
	# under cl_avidemo a RoQ advances by the client's stepped clock, not the
	# wall clock; cl_forceavidemo saves frames outside a game
	"cinematic|+set cl_avidemo 30 +set cl_forceavidemo 1 +set nextmap quit +cinematic idlogo.RoQ"
)
for n in $ONLY; do
	[[ " ${SCENES[*]%%|*} " == *" $n "* ]] || { echo "golden.sh: no scene $n" >&2; exit 2; }
done
q3h_client "$BUILD"
trap q3h_cleanup EXIT
q3h_display
cd "$Q3H_BASE"
fail=0
mkdir -p "$G"
for sc in "${SCENES[@]}"; do
	name=${sc%%|*}
	[ "$ONLY" = "  " ] || [[ $ONLY == *" $name "* ]] || continue
	read -ra args <<<"${sc#*|}"
	run=golden-$name
	H=$(q3h_fresh_home "$run")
	set +e
	timeout -k 5 120 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" +set fs_homepath "$H/home" \
		"${Q3H_CLIENT_CVARS[@]}" "${args[@]}" >"$H/stdout.log" 2>&1
	rc=$?
	set -e
	n=$(ls "$H/$S" 2>/dev/null | wc -l)
	if [ "$rc" != 0 ] || [ "$n" = 0 ] || ! q3h_vkcheck "$H/stdout.log" require >"$H/vkcheck.txt"; then
		echo "golden $name: FAIL (exit $rc, $n frames, $(cat "$H/vkcheck.txt"); see $H)"
		fail=1
		continue
	fi
	(cd "$H/$S" && sha256sum shot*.tga) >"$H/frames.sha256"
	if [ "$MODE" = record ]; then
		cp "$H/frames.sha256" "$G/$name.sha256"
		rm -rf "${H:?}-rec"
		cp -r "$H" "$H-rec"
		echo "golden $name: recorded $n frames"
		continue
	fi
	if [ ! -f "$G/$name.sha256" ]; then
		echo "golden $name: FAIL (not recorded: golden.sh $BUILD record $name)"
		fail=1
		continue
	fi
	if cmp -s "$G/$name.sha256" "$H/frames.sha256"; then
		echo "golden $name: PASS ($n frames identical)"
		continue
	fi
	fail=1
	bad=$(diff "$G/$name.sha256" "$H/frames.sha256" | grep -c '^>' || true)
	echo "golden $name: FAIL ($bad of $(wc -l <"$G/$name.sha256") frames differ, $n captured)"
	if [ -d "$H-rec/$S" ]; then
		q3h_tgacmp -t 1000 "$H-rec/$S" "$H/$S" | sed -n "s/^summary: /  against the recording: /p"
	fi
done
echo "== golden $BUILD: $([ $fail = 0 ] && echo PASS || echo FAIL)"
exit $fail
