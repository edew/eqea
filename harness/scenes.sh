#!/bin/bash
# Scene streams: the renderer as a function. A scene stream is everything the
# client told the renderer in a run (registrations, scenes, 2D pictures, the
# screenshot commands) and what the engine answered it (rust/q3renderer/src/
# scene_stream.rs). Replaying one into a fresh renderer, with the same paks,
# must draw golden.sh's frames: the renderer draws the same from the stream
# alone, with no game, no server and no cgame running.
# usage: scenes.sh BUILD [check|record] [SCENE...]
# record runs each golden scene (golden-scenes.sh) with `+set r_sceneStream
# FILE`, keeps the stream in build/harness-out/scenes/SCENE.q3scene, and
# checks the recording run's own frames against harness/golden/*.sha256 (a
# recording must not move a pixel). check (the default) replays each kept
# stream with `scenereplay FILE` on a client that has loaded nothing (no map,
# no demo), hashes the frames it saves and compares them with the same
# files, recording first when a scene has no stream yet. Naming scenes runs
# only those. Frame hashes are headless (Xvfb, lavapipe) as golden.sh's are.
. "$(dirname "$0")/common.sh"
q3h_baseq3_only scenes.sh
BUILD=$1 MODE=${2:-check}
case $MODE in check | record) ;; *) echo "usage: scenes.sh BUILD [check|record] [SCENE...]" >&2; exit 2 ;; esac
shift $(($# < 2 ? $# : 2))
ONLY=" $* "
export Q3H_NATIVE="ui cgame game"
G=$Q3H_ROOT/harness/golden
S=home/baseq3/screenshots
SC=$Q3H_OUT/scenes
. "$(dirname "$0")/golden-scenes.sh"
for n in $ONLY; do
	[[ " ${SCENES[*]%%|*} " == *" $n "* ]] || { echo "scenes.sh: no scene $n" >&2; exit 2; }
done
q3h_client "$BUILD"
trap q3h_cleanup EXIT
q3h_display
cd "$Q3H_BASE"
mkdir -p "$SC"
fail=0

# run NAME ARGS... -> runs the client in a fresh home, hashes its frames to
# $H/frames.sha256 and checks them against the golden ones
run() {
	local label=$1 name=$2 ; shift 2
	H=$(q3h_fresh_home "scenes-$name-$label")
	[[ " ${args[*]} " != *" q3h_"* ]] || { mkdir -p "$H/home/baseq3" && debugmap "$H/home/baseq3"; }
	set +e
	timeout -k 5 120 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" +set fs_homepath "$H/home" \
		"${Q3H_CLIENT_CVARS[@]}" "$@" >"$H/stdout.log" 2>&1
	rc=$?
	set -e
	n=$(ls "$H/$S" 2>/dev/null | wc -l)
	if [ "$rc" != 0 ] || [ "$n" = 0 ] || ! q3h_vkcheck "$H/stdout.log" require >"$H/vkcheck.txt" ||
		grep -aq '^scenereplay: FAIL' "$H/home/baseq3/qconsole.log"; then
		echo "scenes $name ($label): FAIL (exit $rc, $n frames, $(cat "$H/vkcheck.txt"; grep -a '^scenereplay: FAIL' "$H/home/baseq3/qconsole.log" || true); see $H)"
		return 1
	fi
	(cd "$H/$S" && sha256sum shot*.tga) >"$H/frames.sha256"
	if cmp -s "$G/$name.sha256" "$H/frames.sha256"; then
		echo "scenes $name ($label): PASS ($n frames identical to golden)"
		return 0
	fi
	echo "scenes $name ($label): FAIL ($(diff "$G/$name.sha256" "$H/frames.sha256" | grep -c '^>' || true) of $(wc -l <"$G/$name.sha256") frames differ, $n captured; see $H)"
	return 1
}

for sc in "${SCENES[@]}"; do
	name=${sc%%|*}
	[ "$ONLY" = "  " ] || [[ $ONLY == *" $name "* ]] || continue
	read -ra args <<<"${sc#*|}"
	if [ ! -f "$G/$name.sha256" ]; then
		echo "scenes $name: FAIL (no golden: golden.sh $BUILD record $name)"
		fail=1
		continue
	fi
	stream=$SC/$name.q3scene
	if [ "$MODE" = record ] || [ ! -f "$stream" ]; then
		rm -f "$stream"
		run record "$name" +set r_sceneStream "$stream" "${args[@]}" || { fail=1; continue; }
		[ -s "$stream" ] || { echo "scenes $name: FAIL (no stream written)"; fail=1; continue; }
		echo "scenes $name: recorded $(stat -c %s "$stream") bytes"
		[ "$MODE" = record ] && continue
	fi
	# the replay needs the renderer cvars the scene was started with (the
	# latched and cheat-protected ones), not the game or the demo
	rargs=()
	for ((i = 0; i < ${#args[@]}; i++)); do
		if [ "${args[i]}" = +set ] && [[ ${args[i + 1]:-} == r_* ]]; then
			rargs+=(+set "${args[i + 1]}" "${args[i + 2]}")
		fi
	done
	run replay "$name" "${rargs[@]}" +scenereplay "$stream" +quit || fail=1
done
echo "== scenes $BUILD: $([ $fail = 0 ] && echo PASS || echo FAIL)"
exit $fail
