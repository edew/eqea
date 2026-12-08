#!/bin/bash
# Runs a heavy job (cargo/ninja build, tests, mutant runs, gates, game runs)
# in one of two slots, so at most two heavy jobs run at once on this machine.
# Each job is capped at 8 GB with no swap, and every job runs in one shared
# slice, q3heavy.slice, capped at 18 GB with no swap. If both jobs peak
# together the OOM killer acts inside the slice and leaves the desktop alone.
# 18 GB plus the desktop can exceed the machine's RAM, so every job also
# gets oom_score_adj 1000: a global OOM kills a test job before the desktop.
#
# Slot a builds in cargo's default target directory (rust/target) and slot
# b in rust/target-b, because cargo locks its target directory and the
# second job would otherwise just wait. Q3H_SLOT (a or b) tells the job
# which slot it got. A CARGO_TARGET_DIR the caller set is kept.
#
# Game runs (anything that starts quake3 or q3ded) also take
# q3-game.lock (harness/common.sh does this), because they use fixed UDP
# ports and Xvfb displays.
#
# usage: harness/heavy.sh CMD [ARGS...]
# Overrides for testing: Q3H_HEAVY_DIR (lock directory), Q3H_HEAVY_SLICE,
# Q3H_SLICE_MAX, Q3H_JOB_MAX.
set -eu
dir=${Q3H_HEAVY_DIR:-${XDG_RUNTIME_DIR:-/tmp}}
slice=${Q3H_HEAVY_SLICE:-q3heavy.slice}
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

# --runtime: the cap lives under /run and nothing is written to the user's
# systemd configuration
systemctl --user set-property --runtime "$slice" \
	MemoryMax="${Q3H_SLICE_MAX:-18G}" MemorySwapMax=0

# fd 8 holds the slot lock for the life of the job (systemd-run --scope
# runs the job in this process, so the fd stays open until it ends)
slot=
while :; do
	for s in a b; do
		# slot a's lock is the old single-slot q3-heavy.lock, so jobs
		# still queued under the old script count as slot a
		case $s in a) l=q3-heavy.lock ;; b) l=q3-heavy-b.lock ;; esac
		exec 8>"$dir/$l"
		if flock -n 8; then
			slot=$s
			break 2
		fi
		exec 8>&-
	done
	sleep 2
done

export Q3H_SLOT=$slot
# slot a keeps cargo's default (rust/target for the workspace)
if [ "$slot" = b ] && [ -z "${CARGO_TARGET_DIR:-}" ]; then
	export CARGO_TARGET_DIR=$root/rust/target-b
fi
# inherited by the job: a global OOM picks it before anything on the desktop
echo 1000 >/proc/self/oom_score_adj
exec systemd-run --user --scope -q --slice="$slice" \
	-p MemoryMax="${Q3H_JOB_MAX:-8G}" -p MemorySwapMax=0 "$@"
