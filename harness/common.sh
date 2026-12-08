# Shared setup for the Quake III comparison harness. Source this file.
#
# A "build" names a client/server pair:
#   ref    id's 1.32c Linux binaries in build/reference/game (client runs in
#          Steam Linux Runtime sniper, which supplies 32-bit X11/GL)
#   i386   this source, built 32-bit, in build/i386
#   x64    this source, built 64-bit, in build/x64
#   NAME   any other CMake build in build/NAME (x64-asan, x64-sdl...)
# Every run gets a fresh fs_homepath under build/harness-out, so nothing is
# written to the Steam install or ~/.q3a.

set -eu

Q3H_ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
Q3H_OUT=${Q3H_OUT:-$Q3H_ROOT/build/harness-out}
Q3H_STEAM=${Q3H_STEAM:-/home/ed/snap/steam/common/.local/share/Steam/steamapps/common}
Q3H_PAKS=${Q3H_PAKS:-$Q3H_STEAM/Quake 3 Arena/baseq3}
Q3H_SNIPER=$Q3H_STEAM/SteamLinuxRuntime_sniper/run
# Basepath for our own builds: the Steam paks only, no native game modules, so
# every build runs the shipped 1.32 .qvm files exactly as the reference does.
Q3H_BASEPATH=$Q3H_OUT/basepath

# The same cvars for every client run: 640x480 windowed, no sound, no DGA
# (it does not work under XWayland), the shipped QVMs, no downloads.
Q3H_CLIENT_CVARS=(
	+set logfile 2
	+set s_initsound 0
	+set r_fullscreen 0
	+set r_mode 3
	+set in_dgamouse 0
	+set in_mouse 0
	+set vm_cgame 2 +set vm_game 2 +set vm_ui 2
	+set cl_allowDownload 0
	+set com_introplayed 1
)

mkdir -p "$Q3H_OUT"

q3h_basepath() {
	if [ ! -d "$Q3H_BASEPATH/baseq3" ]; then
		mkdir -p "$Q3H_BASEPATH/baseq3"
		local p
		for p in "$Q3H_PAKS"/pak?.pk3; do
			ln -sf "$p" "$Q3H_BASEPATH/baseq3/"
		done
	fi
}

# q3h_client BUILD -> sets Q3H_CMD (array) and Q3H_BASE for the client.
q3h_client() {
	case "$1" in
	ref)
		Q3H_BASE=$Q3H_ROOT/build/reference/game
		Q3H_CMD=("$Q3H_SNIPER" -- "$Q3H_BASE/quake3.x86")
		;;
	*)
		# any CMake build directory under build/
		q3h_basepath
		Q3H_BASE=$Q3H_BASEPATH
		Q3H_CMD=("$Q3H_ROOT/build/$1/quake3")
		;;
	esac
	[ -e "${Q3H_CMD[-1]}" ] || { echo "missing ${Q3H_CMD[-1]}" >&2; return 2; }
	# builds named *vk* run the Vulkan backend, with Khronos validation
	case "$1" in
	*vk*) Q3H_CMD+=(+set r_glDriver vulkan +set r_vkValidation 1) ;;
	esac
}

# q3h_vkcheck LOG [require] -> for a Vulkan run, print the validation
# layer's message counts; fail on any error, and with "require", also if
# validation was not on. Nothing to check for GL runs.
q3h_vkcheck() {
	grep -aq '^q3vk: ' "$1" 2>/dev/null || return 0
	local e w on=off
	e=$(grep -ac '^VK VALIDATION ERROR' "$1" || true)
	w=$(grep -ac '^VK validation warning' "$1" || true)
	grep -aq '^q3vk: Khronos validation layer enabled' "$1" && on=on
	echo "vulkan: validation $on, $e errors, $w warnings ($(grep -a -m1 '^q3vk: device' "$1" | sed 's/^q3vk: //'))"
	[ "$e" = 0 ] || return 1
	[ "${2:-}" != require ] || [ $on = on ]
}

# q3h_server BUILD -> sets Q3H_CMD (array) and Q3H_BASE for the dedicated server.
q3h_server() {
	case "$1" in
	ref)
		Q3H_BASE=$Q3H_ROOT/build/reference/game
		Q3H_CMD=("$Q3H_BASE/q3ded")
		;;
	*)
		# any CMake build directory under build/
		q3h_basepath
		Q3H_BASE=$Q3H_BASEPATH
		Q3H_CMD=("$Q3H_ROOT/build/$1/q3ded")
		;;
	esac
	[ -e "${Q3H_CMD[-1]}" ] || { echo "missing ${Q3H_CMD[-1]}" >&2; return 2; }
}

# Headless X server (llvmpipe) so image runs are deterministic and do not put
# windows on the desktop. Set Q3H_DISPLAY=host to use $DISPLAY (the GPU).
Q3H_XVFB_PID=
q3h_display() {
	if [ "${Q3H_DISPLAY:-xvfb}" = host ]; then
		export DISPLAY=${DISPLAY:-:0}
		return
	fi
	# Vulkan on the headless server: lavapipe, the CPU driver from the same
	# Mesa as llvmpipe
	export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
	export VK_ICD_FILENAMES=$VK_DRIVER_FILES
	local n
	for n in $(seq 57 90); do
		[ -e /tmp/.X11-unix/X$n ] || [ -e /tmp/.X$n-lock ] && continue
		Xvfb :$n -screen 0 1024x768x24 -nolisten tcp >/dev/null 2>&1 &
		Q3H_XVFB_PID=$!
		export DISPLAY=:$n
		local i
		for i in $(seq 50); do
			[ -e /tmp/.X11-unix/X$n ] && return
			sleep 0.1
		done
		echo "Xvfb did not start" >&2
		return 1
	done
}

q3h_cleanup() {
	[ -n "$Q3H_XVFB_PID" ] && kill "$Q3H_XVFB_PID" 2>/dev/null || true
	Q3H_XVFB_PID=
}

# q3h_fresh_home NAME -> echoes an empty home directory for one run
q3h_fresh_home() {
	local h=$Q3H_OUT/$1
	rm -rf "$h"
	mkdir -p "$h/home"
	echo "$h"
}

q3h_tgacmp() {
	local bin=$Q3H_OUT/tgacmp
	if [ ! -x "$bin" ] || [ "$Q3H_ROOT/harness/tgacmp.c" -nt "$bin" ]; then
		cc -O2 -Wall -o "$bin" "$Q3H_ROOT/harness/tgacmp.c" -lm
	fi
	"$bin" "$@"
}
