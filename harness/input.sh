#!/bin/bash
# Input test: the real client on Xvfb, driven by fake X input (xdotool).
# usage: input.sh BUILD [RUNNAME]
# Checks, through the console log: key press and release reaching binds,
# text typed into the console, mouse buttons, mouse motion turning the view,
# vid_restart into fullscreen and back, and a window resize. Gamepads cannot
# be tested this way.
# xdotool is unpacked without root into build/xdo (apt-get download xdotool
# libxdo3; dpkg-deb -x), as libxkbcommon-x11 is into build/xkb.
. "$(dirname "$0")/common.sh"
q3h_baseq3_only input.sh
BUILD=${1:?usage: input.sh BUILD [RUNNAME]} RUN=${2:-input}
XDO=$Q3H_ROOT/build/xdo
if ! command -v xdotool >/dev/null; then
	[ -x "$XDO/usr/bin/xdotool" ] || { echo "input.sh: no xdotool (see the header)" >&2; exit 2; }
	export PATH="$XDO/usr/bin:$PATH"
	export LD_LIBRARY_PATH="$XDO/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi
q3h_client "$BUILD"
H=$(q3h_fresh_home "$RUN")
LOG=$H/home/baseq3/qconsole.log
PID=
cleanup() {
	[ -n "$PID" ] && kill "$PID" 2>/dev/null || true
	q3h_cleanup
}
trap cleanup EXIT
q3h_display
cd "$Q3H_BASE"

fail=0
check() { # NAME PATTERN [SECS]: wait for PATTERN (a grep -E) in the log
	local i
	for i in $(seq $((${3:-10} * 10))); do
		if grep -aqE -- "$2" "$LOG" 2>/dev/null; then echo "input $1: PASS"; return 0; fi
		kill -0 "$PID" 2>/dev/null || break
		sleep 0.1
	done
	echo "input $1: FAIL (no /$2/ in $LOG)"
	fail=1
	return 1
}
lines() { wc -l <"$LOG" 2>/dev/null || echo 0; }
# new_since N PATTERN: PATTERN appears after line N of the log
new_since() { tail -n +$(($1 + 1)) "$LOG" | grep -aE -- "$2"; }
wait_new() { # N PATTERN [SECS]
	local i
	for i in $(seq $((${3:-10} * 10))); do
		new_since "$1" "$2" && return 0
		kill -0 "$PID" 2>/dev/null || return 1
		sleep 0.1
	done
	return 1
}
key() { xdotool key --delay 60 "$@"; }
# con CMD...: type a command into the console, which must be open
con() { xdotool type --delay 20 "/$*"; key Return; }

mkdir -p "$H/home/baseq3"
cat >"$H/home/baseq3/input.cfg" <<'CFG'
bind g "echo IN_G"
bind a "+left"
bind v "viewpos"
bind mouse1 "echo IN_MOUSE1"
bind mouse2 "echo IN_MOUSE2"
bind mwheelup "echo IN_WHEELUP"
bind mwheeldown "echo IN_WHEELDOWN"
CFG
timeout -k 5 100 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" +set fs_homepath "$H/home" \
	"${Q3H_CLIENT_CVARS[@]}" +set in_mouse 1 +set cl_showmouserate 0 \
	+exec input.cfg \
	+devmap q3dm0 +wait 30 +echo IN_READY >"$H/stdout.log" 2>&1 &
PID=$!
check "start" "^IN_READY" 60 || { tail -20 "$H/stdout.log"; exit 1; }
WIN=$(xdotool search --onlyvisible --name 'Quake III' | head -1)
[ -n "$WIN" ] || { echo "input: no window"; exit 1; }
xdotool windowfocus "$WIN"
xdotool mousemove --window "$WIN" 320 240
sleep 0.3

# (binds are on letters: under Xvfb's keymap xdotool types F-keys with Alt
# held, and default.cfg binds Alt to +strafe)
key g
check "key bind" "^IN_G"

# viewpos's yaw: prints in YAW; sets $YAW
yaw() {
	local n
	n=$(lines)
	key v
	wait_new "$n" '^\(-?[0-9]+ -?[0-9]+ -?[0-9]+\) : -?[0-9]+' 5 || { echo "input: no viewpos"; return 1; }
	YAW=$(new_since "$n" '^\(.*\) : ' | tail -1 | sed 's/.*: //')
}
# delta A B: the turn from yaw A to yaw B, -180..180
delta() { echo $(((($2 - $1) % 360 + 540) % 360 - 180)); }

# a key's press and release both arrive: +left turns the view while held
yaw; y0=$YAW
xdotool keydown a; sleep 0.4; xdotool keyup a
sleep 0.3
yaw; y1=$YAW
sleep 0.5
yaw; y2=$YAW
d=$(delta "$y0" "$y1")
[ "$d" -gt 0 ] && echo "input key down: PASS (turned $d)" || { echo "input key down: FAIL ($y0 -> $y1)"; fail=1; }
[ "$y1" = "$y2" ] && echo "input key up: PASS" || { echo "input key up: FAIL (still turning: $y1 -> $y2)"; fail=1; }

# mouse buttons and the wheel reach binds
xdotool click 1; check "mouse1" "^IN_MOUSE1"
xdotool click 3; check "mouse2" "^IN_MOUSE2"
# (winit reports an XTEST wheel click, which has no scroll valuator, on both
# the press and the release: two notches. Either count passes.)
xdotool click 4; check "wheel up" "^IN_WHEELUP"
xdotool click 5; check "wheel down" "^IN_WHEELDOWN"

# mouse motion turns the view, to the right (yaw falls) and back
yaw; y0=$YAW
for i in $(seq 10); do xdotool mousemove_relative -- 10 0; sleep 0.05; done
sleep 0.3
yaw; y1=$YAW
d=$(delta "$y0" "$y1")
[ "$d" -lt -5 ] && echo "input mouse motion: PASS (turned $d)" || { echo "input mouse motion: FAIL ($y0 -> $y1)"; fail=1; }
for i in $(seq 20); do xdotool mousemove_relative -- -10 0; sleep 0.05; done
sleep 0.3
yaw; y2=$YAW
d=$(delta "$y1" "$y2")
[ "$d" -gt 5 ] && echo "input mouse motion back: PASS (turned $d)" || { echo "input mouse motion back: FAIL ($y1 -> $y2)"; fail=1; }

# the console opens, typed text reaches its line, Enter runs it
key grave
n=$(lines)
con echo hello_console
wait_new "$n" "^hello_console" && echo "input console text: PASS" || { echo "input console text: FAIL"; fail=1; }
n=$(lines)
con echo Ab-9_x.Z
wait_new "$n" "^Ab-9_x.Z" && echo "input console case: PASS" || { echo "input console case: FAIL"; fail=1; }
# line editing: Backspace takes a typed character back (console still open)
n=$(lines)
xdotool type --delay 20 "/echo abcd"; key BackSpace; key Return
wait_new "$n" "^abc $" && echo "input console backspace: PASS" || { echo "input console backspace: FAIL"; fail=1; }
key grave

# Escape opens the in-game menu, which takes the keys (the bind on g does
# not run), and closes it again
key Escape
sleep 0.5
n=$(lines)
key g
sleep 1
new_since "$n" "^IN_G" >/dev/null && { echo "input escape menu: FAIL (g reached the bind)"; fail=1; } || echo "input escape menu: PASS"
key Escape
sleep 0.5
n=$(lines)
key g
wait_new "$n" "^IN_G" && echo "input escape closes menu: PASS" || { echo "input escape closes menu: FAIL"; fail=1; }

# vid_restart into fullscreen and back: the window comes up each time, the
# game goes on, and keys and the mouse still work
for fs in 1 0; do
	n=$(lines)
	key grave
	con set r_fullscreen $fs
	con vid_restart
	wait_new "$n" "^----- finished R_Init" 30 || { echo "input vid_restart $fs: FAIL (no R_Init)"; fail=1; break; }
	want=$([ $fs = 1 ] && echo fullscreen || echo windowed)
	new_since "$n" "^MODE: .* $want" >/dev/null && echo "input vid_restart $want: PASS" || { echo "input vid_restart $want: FAIL"; fail=1; }
	WIN=$(xdotool search --onlyvisible --name 'Quake III' | head -1)
	[ -n "$WIN" ] || { echo "input: no window after vid_restart"; fail=1; break; }
	xdotool windowfocus "$WIN"
	xdotool getwindowgeometry "$WIN" | tr '\n' ' '; echo
	sleep 0.3
	n=$(lines)
	key g
	wait_new "$n" "^IN_G" && echo "input key after vid_restart $want: PASS" || { echo "input key after vid_restart $want: FAIL"; fail=1; }
	n=$(lines)
	xdotool mousemove_relative -- 30 0; sleep 0.05; xdotool mousemove_relative -- 30 0; xdotool click 1
	wait_new "$n" "^IN_MOUSE1" && echo "input mouse after vid_restart $want: PASS" || { echo "input mouse after vid_restart $want: FAIL"; fail=1; }
done

# resizing the window (xdotool windowsize: no window manager here, so the
# X server does it, as a user's drag would): bigger, then smaller. The game
# keeps running, takes input and still renders (a screenshot is read back).
# grab W H: the window's pixels off the X server, as PNG in $H/grab.png
grab() {
	ffmpeg -loglevel error -y -f x11grab -video_size 1024x768 -i "$DISPLAY" -frames:v 1 "$H/grab.png"
}
# lit W H: after a resize, the picture fills the window: the mean of its
# right-hand and bottom edge strips is not black
lit() {
	grab || return 1
	PYTHONWARNINGS=ignore python3 -I - "$H/grab.png" "$1" "$2" <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("L")
w, h = int(sys.argv[2]), int(sys.argv[3])
def mean(box):
    px = list(im.crop(box).getdata())
    return sum(px) / len(px)
r, b = mean((w - 40, 0, w, h)), mean((0, h - 40, w, h))
print("edges: right %.1f bottom %.1f" % (r, b))
sys.exit(0 if r > 3 and b > 3 else 1)
PY
}
for size in "800 600" "320 240" "640 480"; do
	xdotool windowsize "$WIN" $size
	sleep 0.5
	n=$(lines)
	key g
	wait_new "$n" "^IN_G" && echo "input key after resize $size: PASS" || { echo "input key after resize $size: FAIL"; fail=1; }
	n=$(lines)
	key grave
	con screenshot
	key grave
	lit $size || { echo "input picture after resize $size: FAIL"; fail=1; }
	xdotool getwindowgeometry "$WIN" | tr '\n' ' '; echo
	wait_new "$n" "^Wrote screenshots/" && echo "input render after resize $size: PASS" || { echo "input render after resize $size: FAIL"; fail=1; }
done
yaw; y0=$YAW
for i in $(seq 10); do xdotool mousemove_relative -- 10 0; sleep 0.05; done
sleep 0.3
yaw; y1=$YAW
[ "$(delta "$y0" "$y1")" -lt -5 ] && echo "input mouse motion after resize: PASS" || { echo "input mouse motion after resize: FAIL"; fail=1; }

kill -0 "$PID" 2>/dev/null && echo "input client alive: PASS" || { echo "input client alive: FAIL"; fail=1; }
n=$(lines)
key grave; con quit
for i in $(seq 100); do kill -0 "$PID" 2>/dev/null || break; sleep 0.1; done
wait "$PID"; rc=$?
PID=
[ "$rc" = 0 ] && echo "input quit from the console: PASS" || { echo "input quit: FAIL (exit $rc)"; fail=1; }
q3h_vkcheck "$H/stdout.log" require || fail=1
echo "== input $BUILD: $([ $fail = 0 ] && echo PASS || echo FAIL)"
exit $fail
