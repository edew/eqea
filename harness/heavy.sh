#!/bin/bash
# Runs a heavy job (cargo/ninja build, tests, mutant runs, gates, game runs)
# capped at 8 GB with no swap, and one at a time: every heavy job on this
# machine takes the same lock, so parallel work queues instead of running
# the desktop out of memory.
# usage: harness/heavy.sh CMD [ARGS...]
lock=${Q3H_HEAVY_LOCK:-${XDG_RUNTIME_DIR:-/tmp}/q3-heavy.lock}
exec flock "$lock" systemd-run --user --scope -q -p MemoryMax=8G -p MemorySwapMax=0 "$@"
