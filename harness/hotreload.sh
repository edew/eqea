#!/bin/bash
# The edit-run loop (README, "The plan", M5): every run of the client is
# journaled as `last`, and `quake3 +replay last +seek end` plays it again
# under whatever build there is now, and is live where it ended.
# usage: hotreload.sh BUILD
#
# 1. a short local game (golden.sh's mirror scene, ending in +quit) is run
#    with no journal cvars at all: it must leave last-journal.dat and
#    last-journaldata.dat in the home directory.
# 2. `+replay last +seek end` on a copy: the replay's statehash lines are
#    the recording's, its quit does not quit ("Journal replay done: live
#    from"), and it runs on, live, until the timeout stops it, having
#    added frames to the journal.
# 3. the same again on that journal: the replay is the first run and the
#    live part of the second, to the hash.
# 4. `savestate` and `+loadstate`: a state saved in the first run loads
#    into a run that is live at the save, having played the recording's
#    frames up to it.
. "$(dirname "$0")/common.sh"
q3h_baseq3_only hotreload.sh
BUILD=$1
export Q3H_NATIVE="ui cgame game"
fail=0
ok() { echo "hotreload: $1: PASS"; }
bad() { echo "hotreload: $1: FAIL ($2)"; fail=1; }
hashes() { grep -a '^statehash ' "$1"; }

q3h_client "$BUILD"
trap q3h_cleanup EXIT
q3h_display
O=$(q3h_fresh_home hotreload)
rmdir "$O/home"
SETS="+set fixedtime 100"
MAP="+devmap q3dm0 +wait 20 +setviewpos -1150 -1180 30 270 +wait 30"
client() { # client DIR LOG SECONDS ARGS...
	local dir=$1 log=$2 secs=$3
	shift 3
	( cd "$Q3H_BASE" && timeout -k 5 "$secs" "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" +set fs_homepath "$dir" \
		"${Q3H_CLIENT_CVARS[@]}" +set com_statehash 1 "$@" ) >"$log" 2>&1 </dev/null || true
}

mkdir -p "$O/h1"
client "$O/h1" "$O/rec.log" 120 $SETS $MAP +savestate mid +wait 5 +quit
J=$O/h1/baseq3
[ -s "$J/last-journal.dat" ] && [ -s "$J/last-journaldata.dat" ] \
	&& ok "every run is journaled as last ($(stat -c %s "$J/last-journal.dat") bytes of events)" \
	|| bad "last journal" "no last-journal.dat in $J"
n=$(hashes "$O/rec.log" | wc -l)
[ "$n" -gt 20 ] || bad "recording" "only $n statehash lines"

rm -rf "$O/h2"; cp -r "$O/h1" "$O/h2"
client "$O/h2" "$O/live1.log" 25 $SETS +replay last +seek end
if grep -aq 'Journal replay done: live from' "$O/live1.log"; then
	m=$(hashes "$O/live1.log" | wc -l)
	cmp -s <(hashes "$O/rec.log") <(hashes "$O/live1.log" | head -n "$n") \
		&& [ "$m" -gt "$n" ] \
		&& ok "+replay last +seek end: the recording's $n frames, then live ($((m - n)) more)" \
		|| bad "+replay last +seek end" "hash lines differ from the recording's, or no frame after it ($m of $n)"
else
	bad "+replay last +seek end" "never went live: $(grep -a 'journal\|Journal' "$O/live1.log" | head -3)"
fi

rm -rf "$O/h3"; cp -r "$O/h2" "$O/h3"
client "$O/h3" "$O/live2.log" 25 $SETS +replay last +seek end
if grep -aq 'Journal replay done: live from' "$O/live2.log"; then
	m=$(hashes "$O/live1.log" | wc -l)
	cmp -s <(hashes "$O/live1.log" | head -n "$((m - 30))") <(hashes "$O/live2.log" | head -n "$((m - 30))") \
		&& ok "the journal that grew replays as it was played" \
		|| bad "replay of the extended journal" "differs from the run that extended it"
else
	bad "replay of the extended journal" "never went live"
fi

if [ -s "$O/h1/baseq3/mid-state.dat" ]; then
	rm -rf "$O/h4"; mkdir -p "$O/h4/baseq3"; cp "$O/h1/baseq3/mid-state.dat" "$O/h4/baseq3/"
	client "$O/h4" "$O/load.log" 25 $SETS +loadstate mid
	k=$(hashes "$O/load.log" | wc -l)
	if grep -aq 'Journal replay done: live from' "$O/load.log" && [ "$k" -gt 5 ] \
		&& cmp -s <(hashes "$O/load.log" | head -n 5) <(hashes "$O/rec.log" | head -n 5); then
		ok "+loadstate: the saved state is replayed and live ($k frames)"
	else
		bad "+loadstate" "no live handover, or its frames are not the recording's ($k frames)"
	fi
else
	bad "+loadstate" "the first run saved no state"
fi
# 5. time travel in a running client: `rewind` puts the engine back to a
#    snapshot (a copy of everything the game has done, kept every few
#    seconds), replays the journal forward to the time asked for, and goes
#    live there, in the same process: the window, the GPU, the sound device
#    and the socket stay, the renderer's textures are made again from what
#    the copy's store says. The client is driven by fake X input, as
#    input.sh's is. The run plays, rewinds, and
#    compares what it replayed with what it played first:
#    every replayed frame has the hash it had the first time, and a
#    screenshot taken in the replayed stretch, taken again by the replay,
#    is the same picture. (The first pass is the straight run: another run's
#    clock is its own, so its hashes are not ours.)
XDO=$Q3H_ROOT/build/xdo
if ! command -v xdotool >/dev/null; then
	[ -x "$XDO/usr/bin/xdotool" ] && {
		export PATH="$XDO/usr/bin:$PATH"
		export LD_LIBRARY_PATH="$XDO/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
	}
fi
if ! command -v xdotool >/dev/null; then
	bad "time travel" "no xdotool (see input.sh)"
else
	TT_PID=
	tt_start() { # tt_start NAME ARGS...: a client with tt.cfg's binds, its stdout in $O/NAME.log
		local name=$1
		shift
		rm -rf "$O/$name"
		mkdir -p "$O/$name/home/baseq3"
		cat >"$O/$name/home/baseq3/tt.cfg" <<'CFG'
bind g "exec seek.cfg"
bind r "rewind 8"
bind s "screenshot"
bind v "set r_mode 4; vid_restart"
bind d "devmap q3dm1"
bind h "savestate tt1"
bind j "loadstate tt1"
bind q "quit"
CFG
		( cd "$Q3H_BASE" && exec env Q3_TIMELINE_LOG=1 timeout -k 5 150 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" \
			+set fs_homepath "$O/$name/home" "${Q3H_CLIENT_CVARS[@]}" +set com_statehash ${Q3H_TT_STATEHASH:-1} \
			+exec tt.cfg "$@" ) >"$O/$name.log" 2>&1 </dev/null &
		TT_PID=$!
	}
	tt_time() { grep -a '^statehash ' "$1" | tail -n 1 | cut -d' ' -f3; }
	tt_wait() { # tt_wait LOG PATTERN SECS: until PATTERN is in LOG
		local i
		for i in $(seq $(($3 * 10))); do
			grep -aq -- "$2" "$1" && return 0
			kill -0 "$TT_PID" 2>/dev/null || return 1
			sleep 0.1
		done
		return 1
	}
	tt_wait_frame() { # tt_wait_frame LOG N: until the log has a statehash line of frame N or later
		local i f
		for i in $(seq 1200); do
			f=$(grep -a '^statehash ' "$1" | tail -n 1 | cut -d' ' -f2)
			[ "${f:-0}" -ge "$2" ] && return 0
			kill -0 "$TT_PID" 2>/dev/null || return 1
			sleep 0.1
		done
		return 1
	}
	tt_wait_time() { # tt_wait_time LOG MS: until the journal's clock is past MS
		local i t
		for i in $(seq 1200); do
			t=$(tt_time "$1")
			[ "${t:-0}" -ge "$2" ] && return 0
			kill -0 "$TT_PID" 2>/dev/null || return 1
			sleep 0.1
		done
		return 1
	}
	tt_key() { # tt_key KEY: into the client's window
		local w
		w=$(xdotool search --onlyvisible --name 'Quake III' | head -1)
		[ -n "$w" ] || return 1
		xdotool windowfocus "$w"
		xdotool key --delay 60 "$1"
	}
	tt_snaps() { # tt_snaps N [LOG]: until the log says the N'th snapshot was taken
		local i
		for i in $(seq 1200); do
			[ "$(grep -ac '^Timeline: snapshot at' "${2:-$O/ttb.log}")" -ge "$1" ] && return 0
			kill -0 "$TT_PID" 2>/dev/null || return 1
			sleep 0.1
		done
		return 1
	}
	tt_seek_after_picture() { # the journal time 400 ms after the picture was taken (and before the next snapshot)
		awk '/^statehash /{ t = $3 }
			/^Timeline: snapshot at /{ if (shot) { if (!after) after = $4 } else snap = $4 }
			/^Wrote /{ if (!shot) shot = t }
			END { if (!shot) exit 1; at = shot + 400; if (after && at >= after) at = after - 1; print at }' "$1"
	}
	TTMAP="+devmap q3dm0 +wait 20 +setviewpos -1150 -1180 30 270 +wait 30"
	tt_start ttb $SETS $TTMAP
	# Nothing here depends on how fast the machine is: the picture is taken after
	# the second snapshot (the log says when each is taken), and the rewind goes
	# to just after the picture, which the snapshot before it reaches by replaying
	# the frames between (seek.cfg is written once both are known).
	if tt_snaps 2 && tt_wait_frame "$O/ttb.log" $(( $(awk '/^Timeline: snapshot at /{ n++ } n == 2 { sub(/\)/, "", $7); print $7; exit }' "$O/ttb.log") + 60 )) \
		&& tt_key s && tt_wait "$O/ttb.log" '^Wrote ' 30 && tt_key d && tt_snaps 4 \
		&& seek=$(tt_seek_after_picture "$O/ttb.log") && [ -n "$seek" ]; then
		echo "seek $seek" >"$O/ttb/home/baseq3/seek.cfg"
		tt_key g
		if tt_wait "$O/ttb.log" 'Time travel: live at' 90; then
			# on a bit, and a state kept in memory and loaded again
			tt_wait_time "$O/ttb.log" $(($(tt_time "$O/ttb.log") + 2000)) || true
			tt_key h
			tt_wait "$O/ttb.log" 'Kept state tt1' 10 || true
			tt_wait_time "$O/ttb.log" $(($(tt_time "$O/ttb.log") + 2500)) || true
			tt_key j
			tt_wait "$O/ttb.log" 'state tt1 loaded' 60 || true
			# and forward: back before the state (the state is a time that is no
			# more, to the ring), then loaded again: the journal is written back
			tt_wait_time "$O/ttb.log" $(($(tt_time "$O/ttb.log") + 2000)) || true
			n=$(grep -ac 'Time travel: live at' "$O/ttb.log")
			tt_key r
			until [ "$(grep -ac 'Time travel: live at' "$O/ttb.log")" -gt "$n" ]; do
				kill -0 "$TT_PID" 2>/dev/null || break
				sleep 0.2
			done
			tt_key j
			tt_wait "$O/ttb.log" 'state tt1 loaded.*' 60 >/dev/null || true
			until [ "$(grep -ac 'state tt1 loaded' "$O/ttb.log")" -ge 2 ]; do
				kill -0 "$TT_PID" 2>/dev/null || break
				sleep 0.2
			done
			tt_wait_time "$O/ttb.log" $(($(tt_time "$O/ttb.log") + 2000)) || true
		fi
		tt_key q || true
	fi
	wait "$TT_PID" 2>/dev/null || true
	TTB=$O/ttb.log
	if ! grep -aq 'Time travel: live at' "$TTB"; then
		bad "rewind" "no rewind happened: $(grep -a 'Time travel\|seek:\|Timeline' "$TTB" | head -3)"
		tail -n 5 "$TTB"
	else
		grep -a 'Time travel' "$TTB" | head -4 | sed 's/^/hotreload: /'
		live=$(grep -a -m1 'Journal replay done: live from' "$TTB" | sed 's/.*from \([0-9-]*\) ms.*/\1/')
		# every frame played twice, up to where the rewind went live, has the hash it had the first time
		res=$(awk -v X="${live:-0}" '/^statehash /{ f=$2; t=$3; h=$4 $5
			if (f in seen) { if (t <= X) { n++; if (seen[f] != h) { bad++; if (!first) first=f } } } else seen[f]=h }
			END { print n+0, bad+0, first+0 }' "$TTB")
		set -- $res
		# the rewind says how many frames it replayed: all of them were compared (give
		# or take the frame it noticed it was live on), and there were some (the seek
		# was put after the picture, which is after a snapshot, not at one)
		said=$(grep -a -m1 'Time travel: live at' "$TTB" | sed 's/.*, \([0-9]*\) frames replayed.*/\1/')
		if [ "$1" -ge 5 ] && [ "$2" = 0 ] && [ "$(( $1 - ${said:-0} ))" -le 3 ] && [ "$(( ${said:-0} - $1 ))" -le 3 ]; then
			ok "rewind: $1 replayed frames have the hash they had the first time"
		else
			bad "rewind" "$1 replayed frames compared ($said replayed), $2 differ (the first at frame $3)"
		fi
		S=$O/ttb/home/baseq3/screenshots
		if [ -s "$S/shot0000.tga" ] && [ -s "$S/shot0001.tga" ] && cmp -s "$S/shot0000.tga" "$S/shot0001.tga"; then
			ok "rewind: the screenshot taken again by the replay is the same picture"
		else
			bad "rewind screenshot" "shot0000/shot0001 missing or different in $S ($(ls "$S" 2>/dev/null | tr '\n' ' '))"
		fi
		if grep -aq 'VK VALIDATION ERROR' "$TTB"; then
			bad "rewind" "Vulkan validation errors after the rewind"
		fi
		[ "$(grep -ac 'state tt1 loaded' "$TTB")" -ge 2 ] && grep -aq 'Kept state tt1' "$TTB" \
			&& ok "savestate/loadstate in memory, back and forward" || bad "savestate/loadstate in memory" "no two 'state tt1 loaded' in $TTB"
		# the journal the run left is the run: replayed in a new client, every
		# frame has the last hash the run had for it, and it goes live where it ended
		rm -rf "$O/ttr"
		mkdir -p "$O/ttr"
		cp -r "$O/ttb/home" "$O/ttr/home"
		( cd "$Q3H_BASE" && exec timeout -k 5 120 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" \
			+set fs_homepath "$O/ttr/home" "${Q3H_CLIENT_CVARS[@]}" +set com_statehash ${Q3H_TT_STATEHASH:-1} \
			+exec tt.cfg $SETS +replay last +seek end ) >"$O/ttr.log" 2>&1 </dev/null &
		TT_PID=$!
		tt_wait "$O/ttr.log" 'Journal replay done: live from' 100 || true
		sleep 1
		kill "$TT_PID" 2>/dev/null || true
		wait "$TT_PID" 2>/dev/null || true
		# (up to the frame the run ended on: the replay goes on live after it)
		res=$(awk 'FNR==NR { if ($1 == "statehash") { last[$2]=$4 $5; end=$2 } next }
			/^statehash / && $2 <= end { n++; if (last[$2] != $4 $5) { bad++; if (!first) first=$2 } }
			END { print n+0, bad+0, first+0 }' "$TTB" "$O/ttr.log")
		set -- $res
		if [ "$1" -gt 500 ] && [ "$2" = 0 ] && ! grep -aq 'diverged\|truncated' "$O/ttr.log"; then
			ok "the journal a run of rewinds and loads left replays as it ended ($1 frames)"
		else
			bad "replay of the journal left by rewinds" "$1 frames, $2 differ (the first at frame $3): $(grep -a 'diverged\|truncated' "$O/ttr.log" | head -2)"
		fi
	fi
fi
# 6. a snapshot taken before a vid_restart to another video mode is put back too:
#    the frame is made the size it drew at (the window stretches it). The run
#    plays at 640x480, goes to 800x600, and rewinds to its first snapshot, which
#    is of the 640x480 frame: the frames replayed have their first hashes, and a
#    picture taken then is 640x480.
if command -v xdotool >/dev/null; then
	tt_start ttv $SETS $TTMAP
	TTV=$O/ttv.log
	vid_seek() { # one second after the first snapshot
		awk '/^Timeline: snapshot at /{ print $4 + 1000; exit }' "$TTV"
	}
	if tt_snaps 2 "$TTV"; then
		tt_key v
		tt_snaps 3 "$TTV" || true
		echo "seek $(vid_seek)" >"$O/ttv/home/baseq3/seek.cfg"
		tt_key g
		if tt_wait "$TTV" 'Time travel: live at' 60; then
			tt_wait_time "$TTV" $(($(tt_time "$TTV") + 500)) || true
			tt_key s
			tt_wait "$TTV" '^Wrote ' 30 || true
		fi
		tt_key q || true
	fi
	wait "$TT_PID" 2>/dev/null || true
	if ! grep -aq 'Time travel: live at' "$TTV"; then
		bad "rewind across vid_restart" "no rewind happened: $(grep -a 'Time travel\|seek:\|Timeline' "$TTV" | head -3)"
	else
		live=$(grep -a -m1 'Journal replay done: live from' "$TTV" | sed 's/.*from \([0-9-]*\) ms.*/\1/')
		res=$(awk -v X="${live:-0}" '/^statehash /{ f=$2; t=$3; h=$4 $5
			if (f in seen) { if (t <= X) { n++; if (seen[f] != h) { bad++; if (!first) first=f } } } else seen[f]=h }
			END { print n+0, bad+0, first+0 }' "$TTV")
		set -- $res
		shot=$O/ttv/home/baseq3/screenshots/shot0000.tga
		size=$(od -An -tu2 -j12 -N4 "$shot" 2>/dev/null | tr -s ' ')
		if [ "$1" -ge 5 ] && [ "$2" = 0 ] && [ "$size" = " 640 480" ] && ! grep -aq 'VK VALIDATION ERROR' "$TTV"; then
			ok "rewind across vid_restart: $1 replayed frames as the first time, the frame is $size again"
		else
			bad "rewind across vid_restart" "$1 replayed frames, $2 differ (the first at frame $3), picture size '$size', $(grep -ac 'VK VALIDATION ERROR' "$TTV") validation errors"
		fi
	fi
fi
echo "== hotreload $BUILD: $([ $fail = 0 ] && echo PASS || echo FAIL)"
exit $fail
