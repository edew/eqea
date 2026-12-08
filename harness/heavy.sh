#!/bin/bash
# Runs a heavy job (cargo/ninja build, tests, mutant runs, gates, game runs)
# in one of two lanes, so quick jobs never queue behind long ones:
#
#   Q3H_LANE=quick (default): 2 slots, for cargo check/build, differential
#     and unit tests. Slot quick-a builds in cargo's default target
#     directory (rust/target), quick-b in rust/target-b.
#   Q3H_LANE=long: 1 slot, for planted-bug runs, gate.sh, bot matches and
#     lockstep game runs. Builds in rust/target-long. At most 60 minutes:
#     split anything bigger.
#
# A CARGO_TARGET_DIR the caller set is kept (cargo locks its target
# directory, so each slot has its own). Q3H_SLOT names the slot.
#
# Each job is capped at 8 GB with no swap, and every job runs in one shared
# slice, q3heavy.slice, capped at 18 GB with no swap, so if jobs peak
# together the OOM killer acts inside the slice and leaves the desktop alone.
# 18 GB plus the desktop can exceed the machine's RAM, so every job also
# gets oom_score_adj 1000: a global OOM kills a test job before the desktop.
#
# Game runs (anything that starts quake3 or q3ded) also take
# q3-game.lock (harness/common.sh does this), because they use fixed UDP
# ports and Xvfb displays.
#
# usage: [Q3H_LANE=long] harness/heavy.sh CMD [ARGS...]
# Overrides for testing: Q3H_HEAVY_DIR (lock directory), Q3H_HEAVY_SLICE,
# Q3H_SLICE_MAX, Q3H_JOB_MAX, Q3H_LONG_MAX (seconds).
set -eu
dir=${Q3H_HEAVY_DIR:-${XDG_RUNTIME_DIR:-/tmp}}
slice=${Q3H_HEAVY_SLICE:-q3heavy.slice}
lane=${Q3H_LANE:-quick}
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

case $lane in
quick) slots="quick-a quick-b" ;;
long) slots="long" ;;
*) echo "heavy.sh: Q3H_LANE must be quick or long, not '$lane'" >&2; exit 2 ;;
esac

# --runtime: the cap lives under /run and nothing is written to the user's
# systemd configuration
systemctl --user set-property --runtime "$slice" \
	MemoryMax="${Q3H_SLICE_MAX:-18G}" MemorySwapMax=0

# fd 8 holds the slot lock for the life of the job (systemd-run --scope
# runs the job in this process, so the fd stays open until it ends)
slot=
while :; do
	for s in $slots; do
		exec 8>"$dir/q3-$s.lock"
		if flock -n 8; then
			slot=$s
			break 2
		fi
		exec 8>&-
	done
	sleep 2
done

export Q3H_SLOT=$slot Q3H_LANE=$lane
if [ -z "${CARGO_TARGET_DIR:-}" ]; then
	case $slot in
	quick-a) ;; # cargo's default: rust/target for the workspace
	quick-b) export CARGO_TARGET_DIR=$root/rust/target-b ;;
	long) export CARGO_TARGET_DIR=$root/rust/target-long ;;
	esac
fi
limit=()
[ "$lane" = long ] && limit=(timeout -k 30 "${Q3H_LONG_MAX:-3600}")
# inherited by the job: a global OOM picks it before anything on the desktop
echo 1000 >/proc/self/oom_score_adj
exec systemd-run --user --scope -q --slice="$slice" \
	-p MemoryMax="${Q3H_JOB_MAX:-8G}" -p MemorySwapMax=0 "${limit[@]}" "$@"
