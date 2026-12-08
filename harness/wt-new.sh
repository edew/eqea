#!/bin/bash
# Creates a git worktree for one agent's work: build/wt/NAME on a new
# branch wt/NAME from port/x64. Land it with harness/land.sh NAME.
#
# The upstream/ submodule (the oracle crates build from it) is cloned from
# the main checkout's copy with --reference: local, about 0.1 s, nothing
# fetched, and the shared .git/config is left alone.
#
# usage: harness/wt-new.sh NAME
set -eu
name=${1:?usage: wt-new.sh NAME}
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
wt=$root/build/wt/$name
[ -e "$wt" ] && { echo "wt-new: $wt exists" >&2; exit 1; }
mkdir -p "$root/build/wt"
git -C "$root" worktree add -q -b "wt/$name" "$wt" port/x64
git -C "$wt" -c protocol.file.allow=always -c "submodule.upstream.url=$root/upstream" \
	submodule update -q --init --reference "$root/upstream" upstream
echo "$wt (branch wt/$name)"
