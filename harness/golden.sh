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
	# the renderer's debug drawing. r_showsky's sky is q3dm0's skylight
	# (q3dm17's black is no sky to the renderer). Every map here has an
	# initial spawn point: the others spawn the player at random
	"showimages|$MAP +set r_showImages 1 +devmap q3dm17 +wait 10 +set r_showImages 2 +wait 10 +quit"
	"showsky|$MAP +set r_showsky 1 +devmap q3dm0 +wait 30 +quit"
	"overdraw|$MAP +set r_measureOverdraw 1 +set r_speeds 1 +devmap q3dm17 +wait 30 +quit"
	# r_debugSurface 1 draws the patch a trace last hit: here the disc the
	# player stands on, among four pillars in q3dm0's first room
	"debugsurface|$MAP +set r_debugSurface 1 +devmap q3dm0 +wait 40 +setviewpos -814 -1136 60 0 +wait 20 +quit"
	# no shipped map has an entity whose model does not load (RB_SurfaceAxis)
	# or a target_laser (RB_SurfaceBeam): debugmap makes them
	"axis|$MAP +devmap q3h_axis +wait 40 +quit"
	"beam|$MAP +set r_fastsky 1 +set r_drawworld 0 +devmap q3h_beam +wait 40 +setviewpos -300 0 24 0 +wait 20 +quit"
)
# debugmap DIR -> DIR/zzq3hdebug.pk3, two maps edited from the paks':
#   q3h_axis: q3dm0 with its rotating fembot in front of the spawn point, a
#     model2 that does not exist in place of the fembot
#   q3h_beam: q3dm17 with a target_laser pointing up. As in 1.32, the beam is
#     drawn from the world origin (RB_SurfaceBeam leaves the laser's origin
#     out, and non-model entities have the world's orientation), with the
#     default shader, which sorts before every other: the world covers it,
#     so the scene draws none (r_drawworld 0; r_fastsky clears the frame).
debugmap() {
	python3 -I - "$Q3H_BASE/baseq3/pak0.pk3" "$1/zzq3hdebug.pk3" <<'EOF'
import struct, sys, zipfile
pak = zipfile.ZipFile(sys.argv[1])
def edit(bsp, subs, add=b""):
    bsp = bytearray(pak.read("maps/%s.bsp" % bsp))
    ofs, n = struct.unpack_from("<ii", bsp, 8)  # lump 0, the entity string
    ents = bsp[ofs:ofs + n].rstrip(b"\0")
    for old, new in subs:
        assert ents.count(old) == 1
        ents = ents.replace(old, new)
    ents += add
    bsp += b"\0" * (-len(bsp) % 4)
    struct.pack_into("<ii", bsp, 8, len(bsp), len(ents) + 1)
    return bytes(bsp + ents + b"\0")
with zipfile.ZipFile(sys.argv[2], "w", zipfile.ZIP_STORED) as z:
    z.writestr("maps/q3h_axis.bsp", edit("q3dm0", [
        (b'"-1465 -1596 22"', b'"-1150 -1100 40"'),
        (b"models/mapobjects/bitch/fembotbig.md3", b"models/q3h/missing.md3")]))
    z.writestr("maps/q3h_beam.bsp", edit("q3dm17", [], b'{\n"classname" "target_laser"\n'
        b'"spawnflags" "1"\n"origin" "-100 0 40"\n"angles" "-90 0 0"\n}\n'))
EOF
}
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
	[[ " ${args[*]} " != *" q3h_"* ]] || { mkdir -p "$H/home/baseq3" && debugmap "$H/home/baseq3"; }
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
