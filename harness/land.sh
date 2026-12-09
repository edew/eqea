#!/bin/bash
# Lands a worktree branch (made by harness/wt-new.sh) on port/x64:
#  1. checks the worktree has no uncommitted changes and the branch does
#     not touch upstream/
#  2. rebases the branch onto port/x64 (stops on a conflict: resolve it in
#     the worktree, commit, and run land.sh again)
#  3. in the quick lane, without holding any lock: cargo check --workspace
#     --all-targets, and the tests of every rust/ crate the branch changes in
#     the quick profile (release optimisation with debug assertions; skip
#     them with --no-test)
#  4. takes the land lock and, if port/x64 moved during step 3:
#     - when the new commits touch a crate the tested crates depend on (or
#       the workspace's Cargo.toml/Cargo.lock/.cargo), releases the lock and
#       goes back to step 2 (at most 3 times, then tests under the lock);
#     - otherwise rebases again and reruns only cargo check, under the lock
#  5. fast-forwards port/x64 in the main checkout (git merge --ff-only).
#     If the main checkout has uncommitted edits to files the branch
#     changes, git refuses and nothing is landed.
# Testing outside the lock lets agents' landings test in parallel; only the
# short re-check and the fast-forward are serial. fulltest.sh after a batch
# catches what per-crate testing cannot.
#
# Shared files (rust/Cargo.toml members, rust/Cargo.lock)
# change only through a landing or by the integrating session.
#
# usage: harness/land.sh NAME [--no-test]
set -eu
name=${1:?usage: land.sh NAME [--no-test]}
test=1
[ "${2:-}" = --no-test ] && test=0
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
wt=$root/build/wt/$name
branch=wt/$name
lockfile=${XDG_RUNTIME_DIR:-/tmp}/q3-land.lock
[ -d "$wt" ] || { echo "land: no worktree $wt" >&2; exit 1; }

cd "$wt"
[ "$(git rev-parse --abbrev-ref HEAD)" = "$branch" ] ||
	{ echo "land: $wt is not on $branch" >&2; exit 1; }
dirty=$(git status --porcelain)
[ -z "$dirty" ] || { echo "land: uncommitted changes in $wt:" >&2; echo "$dirty" >&2; exit 1; }

rebase() {
	git rebase -q port/x64 || {
		echo "land: rebase onto port/x64 stopped on a conflict; resolve it in $wt" \
			"(git rebase --continue), then run land.sh again" >&2
		exit 1
	}
}
check() { (cd rust && "$root/harness/heavy.sh" sh -c "$1") || { echo "land: check/tests failed; nothing landed" >&2; exit 1; }; }

tries=0
locked=0
while :; do
	rebase
	base=$(git rev-parse port/x64)
	changed=$(git diff --name-only port/x64...HEAD)
	[ -n "$changed" ] || { echo "land: $branch has nothing to land"; exit 0; }
	if echo "$changed" | grep -qx 'upstream'; then
		echo "land: $branch changes the upstream submodule; drop that change" >&2
		exit 1
	fi
	crates=$(echo "$changed" | sed -n 's|^rust/\([^/]*\)/.*|\1|p' | sort -u |
		while read -r c; do [ -f "rust/$c/Cargo.toml" ] && echo "-p $c"; done | tr '\n' ' ')
	echo "land: $branch: $(echo "$changed" | wc -l) files; crates: ${crates:-none}"
	cmd="cargo check -j 6 --workspace --all-targets"
	[ $test = 1 ] && [ -n "$crates" ] &&
		cmd="$cmd && RUST_TEST_THREADS=4 cargo test -j 6 --profile quick $crates"
	check "$cmd"
	if [ $locked = 0 ]; then
		exec 9>"$lockfile"
		echo "land: waiting for the land lock"
		flock 9
	fi
	[ "$(git rev-parse port/x64)" = "$base" ] && break
	# port/x64 moved while testing: which crates do the tested ones depend on?
	moved=$(git diff --name-only "$base" port/x64)
	deps=$( [ -n "$crates" ] && (cd rust && cargo tree --offline -q -e normal,build,dev \
		--prefix none $crates 2>/dev/null) | sed -n 's|^\([^ ]*\) v[^ ]* (\(/[^)]*\)).*|\2|p' | sort -u)
	hit=$(echo "$moved" | grep -E '^rust/(Cargo\.toml|Cargo\.lock|\.cargo/)' || true)
	for d in $deps; do
		rel=${d#"$wt"/}
		hit=$hit$(echo "$moved" | grep "^$rel/" || true)
		# q3headers writes the oracles' trees from upstream-patches/
		[ "$rel" = rust/q3headers ] && hit=$hit$(echo "$moved" | grep '^upstream-patches/' || true)
	done
	if [ -z "$hit" ] || [ $test = 0 ]; then
		echo "land: port/x64 moved; the new commits touch nothing the tested crates depend on: rebase and check"
		rebase
		check "cargo check -j 6 --workspace --all-targets"
		break
	fi
	tries=$((tries + 1))
	if [ $tries -ge 3 ]; then
		echo "land: port/x64 moved under the tests $tries times; testing under the lock"
		locked=1
	else
		echo "land: port/x64 moved and touches what the tested crates depend on: retesting"
		flock -u 9
		exec 9>&-
	fi
done

cd "$root"
[ "$(git rev-parse --abbrev-ref HEAD)" = port/x64 ] ||
	{ echo "land: the main checkout is not on port/x64" >&2; exit 1; }
# staged changes in the main checkout belong to someone's commit in
# progress; landing under them risks that commit sweeping in the wrong
# files (as d526e31 did), so wait until the index is clean
git diff --cached --quiet ||
	{ echo "land: the main checkout has staged changes; try again once they are committed" >&2; exit 1; }
git merge -q --ff-only "$branch"
echo "land: port/x64 is now $(git log --oneline -1)"
