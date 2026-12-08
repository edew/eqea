#!/bin/bash
# Lands a worktree branch (made by harness/wt-new.sh) on port/x64:
#  1. takes the land lock, so landings happen one at a time
#  2. checks the worktree has no uncommitted changes and the branch does
#     not touch upstream/
#  3. rebases the branch onto port/x64 (stops on a conflict: resolve it in
#     the worktree, commit, and run land.sh again)
#  4. in the quick lane: cargo check --workspace --all-targets, and the tests
#     of every rust/ crate the branch changes (skip them with --no-test)
#  5. fast-forwards port/x64 in the main checkout (git merge --ff-only).
#     If the main checkout has uncommitted edits to files the branch
#     changes, git refuses and nothing is landed.
#
# Shared files (rust/Cargo.toml members, rust/Cargo.lock, CMakeLists.txt)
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
[ -d "$wt" ] || { echo "land: no worktree $wt" >&2; exit 1; }

exec 9>"${XDG_RUNTIME_DIR:-/tmp}/q3-land.lock"
echo "land: waiting for the land lock"
flock 9

cd "$wt"
[ "$(git rev-parse --abbrev-ref HEAD)" = "$branch" ] ||
	{ echo "land: $wt is not on $branch" >&2; exit 1; }
dirty=$(git status --porcelain)
[ -z "$dirty" ] || { echo "land: uncommitted changes in $wt:" >&2; echo "$dirty" >&2; exit 1; }

git rebase -q port/x64 || {
	echo "land: rebase onto port/x64 stopped on a conflict; resolve it in $wt" \
		"(git rebase --continue), then run land.sh again" >&2
	exit 1
}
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
[ $test = 1 ] && [ -n "$crates" ] && cmd="$cmd && RUST_TEST_THREADS=4 cargo test -j 6 $crates"
(cd rust && "$root/harness/heavy.sh" sh -c "$cmd") ||
	{ echo "land: check/tests failed; nothing landed" >&2; exit 1; }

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
