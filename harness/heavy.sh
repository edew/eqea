#!/bin/bash
# Runs a heavy job (cargo build or xtask dist, tests, mutant runs, gates, game runs)
# in one of two lanes, so quick jobs never queue behind long ones:
#
#   Q3H_LANE=quick (default): 3 slots, for cargo check/build, differential
#     and unit tests. Slot quick-a builds in cargo's default target
#     directory (rust/target), quick-b in rust/target-b, quick-c in
#     rust/target-c. CPU weight 1000.
#   Q3H_LANE=long: 2 slots, for planted-bug runs, gate.sh, bot matches and
#     lockstep game runs. Slot long builds in rust/target-long, long-b in
#     rust/target-long-b; their game runs use separate UDP ports, Xvfb
#     displays and game locks (harness/common.sh). At most 60 minutes:
#     split anything bigger. CPU weight "idle": it gets only the CPU the
#     quick lane leaves, so it never slows a quick job down.
#
# A CARGO_TARGET_DIR the caller set is kept (cargo locks its target
# directory, so each slot has its own). Q3H_SLOT names the slot.
# The target directories belong to the checkout the job runs in (the git
# top level of the current directory), not to the checkout heavy.sh lives
# in: worktrees under build/wt/ run the main checkout's heavy.sh, and a
# shared target directory let one worktree's build replace another's
# cdylib (fixed names in deps/) in the middle of its test run.
#
# Each job is capped at 8 GB with no swap, and every job runs in one shared
# slice, q3heavy.slice, capped at 18 GB with no swap (MemoryHigh 16 GB
# throttles and reclaims before that), so if jobs peak together the OOM
# killer acts inside the slice and leaves the desktop alone. Each job's peak
# memory is appended to build/harness-out/heavy-peaks.tsv.
# 18 GB plus the desktop can exceed the machine's RAM, so every job also
# gets oom_score_adj 1000: a global OOM kills a test job before the desktop.
#
# Game runs (anything that starts quake3 or q3ded) also take a game lock
# (harness/common.sh does this): q3-game.lock for game lane 0 (every slot
# but long-b, and runs outside heavy.sh), q3-game-1.lock for lane 1 (long-b),
# because each lane uses fixed UDP ports and Xvfb displays.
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
quick) slots="quick-a quick-b quick-c" ;;
long) slots="long long-b" ;;
*) echo "heavy.sh: Q3H_LANE must be quick or long, not '$lane'" >&2; exit 2 ;;
esac

# --runtime: the cap lives under /run and nothing is written to the user's
# systemd configuration
systemctl --user set-property --runtime "$slice" \
	MemoryHigh="${Q3H_SLICE_HIGH:-16G}" MemoryMax="${Q3H_SLICE_MAX:-18G}" MemorySwapMax=0
# one child slice per lane ("a-b.slice" is a child of "a.slice"): the quick
# lane wins any contention for CPU and disk, the long lane runs on what is left
lslice=${slice%.slice}-$lane.slice
case $lane in
quick) systemctl --user set-property --runtime "$lslice" CPUWeight=1000 IOWeight=1000 ;;
long) systemctl --user set-property --runtime "$lslice" CPUWeight=idle IOWeight=1 ;;
esac

# fd 8 holds the slot lock for the life of the job (systemd-run --scope
# runs the job in this process, so the fd stays open until it ends)
slot=
waited=$(date +%s)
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

export Q3H_WAIT=$(( $(date +%s) - waited ))
export Q3H_SLOT=$slot Q3H_LANE=$lane Q3H_CMD="${*:0:0}$*"
top=$(git rev-parse --show-toplevel 2>/dev/null || echo "$root")
if [ -z "${CARGO_TARGET_DIR:-}" ]; then
	case $slot in
	quick-a) export CARGO_TARGET_DIR=$top/rust/target ;;
	quick-b) export CARGO_TARGET_DIR=$top/rust/target-b ;;
	quick-c) export CARGO_TARGET_DIR=$top/rust/target-c ;;
	long) export CARGO_TARGET_DIR=$top/rust/target-long ;;
	long-b) export CARGO_TARGET_DIR=$top/rust/target-long-b ;;
	esac
fi
limit=()
[ "$lane" = long ] && limit=(timeout -k 30 "${Q3H_LONG_MAX:-3600}")
peaks=${Q3H_PEAKS:-$root/build/harness-out/heavy-peaks.tsv}
mkdir -p "$(dirname "$peaks")"
# inherited by the job: a global OOM picks it before anything on the desktop
echo 1000 >/proc/self/oom_score_adj
# The job runs under a small bash that, when it ends, appends the scope's
# peak memory, wall time, exit status, command and the seconds it waited
# for a slot to $peaks (data for sizing slots).
exec systemd-run --user --scope -q --slice="$lslice" \
	-p MemoryMax="${Q3H_JOB_MAX:-8G}" -p MemorySwapMax=0 \
	bash -c 'start=$(date +%s); "$@"; rc=$?
		cg=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)
		printf "%s\t%s\t%s\t%d\t%s\t%s\t%s\n" "$(date +%F_%T)" "$Q3H_SLOT" \
			"$(( $(cat "$cg/memory.peak" 2>/dev/null || echo 0) / 1048576 ))MB" \
			$(( $(date +%s) - start )) "$rc" "${Q3H_CMD:0:120}" "$Q3H_WAIT" >>"'"$peaks"'" 2>/dev/null
		exit $rc' q3h-job "${limit[@]}" "$@"
