#!/bin/bash
# The whole workspace's tests in release: every crate's unit, differential
# and lockstep tests, in heavy.sh's long lane. Run it after each
# integration and once after any batch of landings: a test binary that
# only land.sh's per-crate run would reach can otherwise fail unnoticed
# (qcommon's compare_cmd did, from 1a163ec to bf4c84f).
# With Q3H_REQUIRE_PAKS=1, a test that needs id's paks fails when it finds
# none instead of skipping (q3testkit::paks), so a machine without them
# cannot pass the suite with most of the map, botlib, renderer and
# lockstep coverage gone.
# usage: harness/fulltest.sh [NAME]   (from any directory of a checkout)
# Writes build/harness-out/fulltest[-NAME].log, and one line to
# build/harness-out/fulltest[-NAME].txt:
#   PASS|FAIL <commit> <passed> passed <failed> failed <secs>s [failing binaries]
# Exit status: cargo's.
set -u
top=$(git -C "${PWD}" rev-parse --show-toplevel) || exit 2
H=$(cd "$(dirname "$0")" && pwd)
out=$top/build/harness-out
mkdir -p "$out"
tag=fulltest${1:+-$1}
log=$out/$tag.log
commit=$(git -C "$top" describe --always --dirty)
t0=$(date +%s)
(cd "$top/rust" && Q3H_LANE=long "$H/heavy.sh" env RUST_TEST_THREADS=4 Q3H_REQUIRE_PAKS=1 \
	cargo test -j 6 --release --workspace --no-fail-fast) > "$log" 2>&1
rc=$?
secs=$(($(date +%s) - t0))
passed=$(grep -E '^test result:' "$log" | sed -E 's/.* ([0-9]+) passed.*/\1/' | paste -sd+ | bc)
failed=$(grep -E '^test result:' "$log" | sed -E 's/.* ([0-9]+) failed.*/\1/' | paste -sd+ | bc)
# cargo names each failing binary in backquotes: `-p qcommon --test compare_cmd`
bins=$(grep -oE '`-p [^`]+`' "$log" | tr -d '`' | tr ' ' ':' | sort -u | paste -sd, -)
[ $rc = 0 ] && r=PASS || r=FAIL
line="$r $commit ${passed:-0} passed ${failed:-0} failed ${secs}s${bins:+ $bins}"
echo "$line" > "$out/$tag.txt"
echo "$line"
exit $rc
