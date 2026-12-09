# Shared setup for the Quake III comparison harness. Source this file.
#
# A "build" names a client/server pair:
#   ref    id's 1.32c Linux binaries in build/reference/game (client runs in
#          Steam Linux Runtime sniper, which supplies 32-bit X11/GL)
#   NAME   a build of this source in build/NAME (cargo xtask dist NAME: x64-vk,
#          x64-vk-asan...)
# Every run gets a fresh fs_homepath under build/harness-out, so nothing is
# written to the Steam install or ~/.q3a.

set -eu

Q3H_ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
Q3H_OUT=${Q3H_OUT:-$Q3H_ROOT/build/harness-out}
Q3H_STEAM=${Q3H_STEAM:-$HOME/snap/steam/common/.local/share/Steam/steamapps/common}
Q3H_PAKS=${Q3H_PAKS:-$Q3H_STEAM/Quake 3 Arena/baseq3}
Q3H_SNIPER=$Q3H_STEAM/SteamLinuxRuntime_sniper/run

# Q3H_GAME=missionpack: every run plays Team Arena (+set fs_game missionpack)
# on the baseq3 paks plus Team Arena's: Steam's missionpack/pak0.pk3 and the
# 1.32 point release's pak1-3 (1.32's cgame, game and ui QVMs; Steam ships
# only pak0), which the reference install has in build/reference/game/
# missionpack. Logs are then in HOME/missionpack, and Q3H_NATIVE's modules
# come from build/BUILD/missionpack. Default baseq3.
Q3H_GAME=${Q3H_GAME:-baseq3}
case $Q3H_GAME in
baseq3 | missionpack) ;;
*) echo "harness: Q3H_GAME: baseq3 or missionpack, not $Q3H_GAME" >&2; exit 2 ;;
esac
Q3H_MPPAKS=("$Q3H_PAKS/../missionpack" "$Q3H_ROOT/build/reference/game/missionpack")

# Basepath for our own builds: the Steam paks only, no native game modules, so
# every build runs the shipped 1.32 .qvm files exactly as the reference does.
# One per game, so a baseq3 basepath never holds Team Arena.
Q3H_BASEPATH=$Q3H_OUT/basepath
[ "$Q3H_GAME" = baseq3 ] || Q3H_BASEPATH=$Q3H_OUT/basepath-$Q3H_GAME

# The same cvars for every client run: 640x480 windowed, no sound, no DGA
# (it does not work under XWayland), no downloads. (Which VMs run is set
# per build in q3h_client: the shipped QVMs, or Q3H_NATIVE's modules.)
Q3H_CLIENT_CVARS=(
	+set logfile 2
	+set s_initsound 0
	+set r_fullscreen 0
	+set r_mode 3
	+set in_dgamouse 0
	+set in_mouse 0
	+set cl_allowDownload 0
	+set com_introplayed 1
)

# Q3H_NATIVE="ui cgame game" (any of them): our builds run those modules
# natively (vm_X 0) instead of the shipped QVMs: the ones linked into quake3
# and q3ded, baseq3's or missionpack's by fs_game. The reference always runs
# the QVMs.
Q3H_NATIVE=${Q3H_NATIVE:-}
# q3h_vm_cvars BUILD -> the +set vm_* arguments for BUILD (QVMs for ref)
q3h_vm_cvars() {
	local m ui=2 cgame=2 game=2
	if [ "$1" != ref ]; then
		for m in $Q3H_NATIVE; do
			case $m in
			ui) ui=0 ;;
			cgame) cgame=0 ;;
			game) game=0 ;;
			*) echo "harness: Q3H_NATIVE: unknown module $m" >&2; exit 2 ;;
			esac
		done
	fi
	Q3H_VM_GAME=$game
	Q3H_VM_CVARS=(+set vm_cgame "$cgame" +set vm_game "$game" +set vm_ui "$ui")
}

mkdir -p "$Q3H_OUT"

# q3h_link_paks DIR -> DIR/baseq3 links the Steam paks; for missionpack,
# DIR/missionpack links Team Arena's too (Q3H_MPPAKS, later dirs win)
q3h_link_paks() {
	local p
	mkdir -p "$1/baseq3"
	for p in "$Q3H_PAKS"/pak?.pk3; do
		ln -sf "$p" "$1/baseq3/"
	done
	[ "$Q3H_GAME" = missionpack ] || return 0
	mkdir -p "$1/missionpack"
	for p in "${Q3H_MPPAKS[0]}"/pak?.pk3 "${Q3H_MPPAKS[1]}"/pak?.pk3; do
		[ -e "$p" ] && ln -sf "$(readlink -f "$p")" "$1/missionpack/"
	done
	for p in 0 1 2 3; do
		[ -e "$1/missionpack/pak$p.pk3" ] || {
			echo "harness: Team Arena's pak$p.pk3 is in none of ${Q3H_MPPAKS[*]}" >&2
			return 2
		}
	done
}

q3h_basepath() {
	if [ ! -d "$Q3H_BASEPATH/$Q3H_GAME" ]; then
		q3h_link_paks "$Q3H_BASEPATH" || { rm -rf "${Q3H_BASEPATH:?}/$Q3H_GAME"; return 2; }
	fi
}

# q3h_native_basepath BUILD -> Q3H_BASE: the shared basepath, since our
# builds link their native modules in. A build from before that, which has
# Q3H_NATIVE's modules as build/BUILD/$Q3H_GAME/*x86_64.so (build/ref-cnative:
# id's C cgame, with a quake3 that dlopens it), gets a basepath of its own
# with them (build/BUILD/harness-base), as every build once did.
q3h_native_basepath() {
	Q3H_BASE=$Q3H_BASEPATH
	[ -n "$Q3H_NATIVE" ] || return 0
	local m so dlls=()
	for m in $Q3H_NATIVE; do
		case $m in game) so=qagamex86_64.so ;; *) so=${m}x86_64.so ;; esac
		[ -e "$Q3H_ROOT/build/$1/$Q3H_GAME/$so" ] && dlls+=("$so")
	done
	[ ${#dlls[@]} -gt 0 ] || return 0
	Q3H_BASE=$Q3H_ROOT/build/$1/harness-base
	rm -rf "$Q3H_BASE"
	q3h_link_paks "$Q3H_BASE"
	for so in "${dlls[@]}"; do
		ln -sf "$Q3H_ROOT/build/$1/$Q3H_GAME/$so" "$Q3H_BASE/$Q3H_GAME/$so"
	done
}

# q3h_game_cvars -> appends +set fs_game to Q3H_CMD for missionpack (baseq3
# runs keep the command line they had)
q3h_game_cvars() {
	[ "$Q3H_GAME" = baseq3 ] || Q3H_CMD+=(+set fs_game "$Q3H_GAME")
}

# q3h_baseq3_only SCRIPT -> scripts whose checks and reference captures are
# baseq3's (four.dm_68, the download mod) stop under Q3H_GAME=missionpack
q3h_baseq3_only() {
	[ "$Q3H_GAME" = baseq3 ] && return
	echo "$1: baseq3 only (Q3H_GAME=$Q3H_GAME)" >&2
	exit 2
}

# One game run at a time per game lane. Lane 1 is heavy.sh's long-b slot;
# every other slot, and a run outside heavy.sh, is lane 0. Each lane has its
# own lock (q3-game.lock, q3-game-1.lock), UDP ports and Xvfb displays, so
# the two long-lane slots can run games at the same time. q3h_client and
# q3h_server take the lane's lock and hold it on fd 7 until the script
# exits. Q3H_GAME_LOCKED tells scripts this one starts (gate.sh -> net.sh)
# that it is held already.
# Harness game runs use UDP 29600-29699 only (never the default 27960), so a
# stray q3ded elsewhere cannot break a gate: lane 0 29600-29649, lane 1
# 29650-29699. Clients bind Q3H_PORT_CLIENT unless the script passes its own
# +set net_port later on the command line; a server's clients use
# Q3H_PORT_SERVER + 10.
case ${Q3H_SLOT:-} in long-b) Q3H_GAME_LANE=1 ;; *) Q3H_GAME_LANE=0 ;; esac
Q3H_PORT_LO=$((29600 + 50 * Q3H_GAME_LANE))
Q3H_PORT_CLIENT=$Q3H_PORT_LO
Q3H_PORT_SERVER=$((Q3H_PORT_LO + 10))
q3h_game_lock() {
	[ -n "${Q3H_GAME_LOCKED:-}" ] && return
	local lock=q3-game.lock
	[ "$Q3H_GAME_LANE" = 0 ] || lock=q3-game-$Q3H_GAME_LANE.lock
	exec 7>"${Q3H_HEAVY_DIR:-${XDG_RUNTIME_DIR:-/tmp}}/$lock"
	flock 7
	export Q3H_GAME_LOCKED=1
	# a game run outside the lock (an ad-hoc q3ded) holding this lane's
	# ports makes every map report a bind error; say so and stop
	local busy hi=$((Q3H_PORT_LO + 49))
	busy=$(ss -Hlunp "sport >= :$Q3H_PORT_LO and sport <= :$hi" 2>/dev/null || true)
	if [ -n "$busy" ]; then
		echo "harness: UDP ports $Q3H_PORT_LO-$hi (game lane $Q3H_GAME_LANE) are in use outside $lock:" >&2
		echo "$busy" >&2
		exit 3
	fi
}

# q3h_client BUILD -> sets Q3H_CMD (array) and Q3H_BASE for the client.
q3h_client() {
	q3h_game_lock
	case "$1" in
	ref)
		Q3H_BASE=$Q3H_ROOT/build/reference/game
		Q3H_CMD=("$Q3H_SNIPER" -- "$Q3H_BASE/quake3.x86")
		;;
	*)
		# any build directory under build/ (cargo xtask dist)
		q3h_basepath
		q3h_native_basepath "$1"
		Q3H_CMD=("$Q3H_ROOT/build/$1/quake3")
		;;
	esac
	[ -e "${Q3H_CMD[-1]}" ] || { echo "missing ${Q3H_CMD[-1]}" >&2; return 2; }
	# our builds render with the Vulkan backend: Khronos validation on
	case "$1" in
	ref) ;;
	*) Q3H_CMD+=(+set r_vkValidation 1) ;;
	esac
	Q3H_CMD+=(+set net_port "$Q3H_PORT_CLIENT")
	q3h_game_cvars
	q3h_vm_cvars "$1"
	Q3H_CMD+=("${Q3H_VM_CVARS[@]}")
}

# q3h_vkcheck LOG [require] -> for a Vulkan run, print the validation
# layer's message counts; fail on any error, and with "require", also if
# validation was not on. Nothing to check for the reference's GL runs.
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
	q3h_game_lock
	case "$1" in
	ref)
		Q3H_BASE=$Q3H_ROOT/build/reference/game
		Q3H_CMD=("$Q3H_BASE/q3ded")
		;;
	*)
		# any build directory under build/ (cargo xtask dist)
		q3h_basepath
		q3h_native_basepath "$1"
		Q3H_CMD=("$Q3H_ROOT/build/$1/q3ded")
		;;
	esac
	[ -e "${Q3H_CMD[-1]}" ] || { echo "missing ${Q3H_CMD[-1]}" >&2; return 2; }
	Q3H_CMD+=(+set net_port "$Q3H_PORT_SERVER")
	q3h_game_cvars
	q3h_vm_cvars "$1"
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
	# SDL3 prefers Wayland when WAYLAND_DISPLAY is set, which would put the
	# window on the desktop compositor instead of this X server
	unset WAYLAND_DISPLAY
	export SDL_VIDEO_DRIVER=x11
	local n
	# each game lane searches its own range, so two lanes starting at
	# once do not race for the same display
	for n in $(seq $((57 + 20 * Q3H_GAME_LANE)) $((76 + 20 * Q3H_GAME_LANE))); do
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
	if [ ! -x "$bin" ] || [ "$Q3H_ROOT/harness/tgacmp.rs" -nt "$bin" ]; then
		rustc -O --edition 2021 -o "$bin" "$Q3H_ROOT/harness/tgacmp.rs"
	fi
	"$bin" "$@"
}
