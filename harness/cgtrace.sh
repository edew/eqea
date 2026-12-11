#!/bin/bash
# Play four.dm_68 with the shipped cgame QVM, then with our Rust cgame, each
# writing what it hands the renderer and the sound system (CG_TRACE, see
# cl_cgame.rs), and compare the two traces. The Rust cgame computes as the
# QVM does, so they match word for word; on a difference this prints the
# first differing lines and the frame (RenderScene count) they are in.
# usage: cgtrace.sh BUILD
# The rest of Q3H_NATIVE ("ui game" by default) runs natively in both.
. "$(dirname "$0")/common.sh"
B=$1
OTHERS=$(echo " ${Q3H_NATIVE:-ui game} " | sed 's/ cgame / /')
T=$Q3H_OUT/cgtrace-$B
mkdir -p "$T"
CG_TRACE=$T/qvm.txt Q3H_NATIVE="$OTHERS" "$(dirname "$0")/avidemo.sh" "$B" "$B-cgtrace-qvm"
CG_TRACE=$T/rust.txt Q3H_NATIVE="$OTHERS cgame" "$(dirname "$0")/avidemo.sh" "$B" "$B-cgtrace-rust"
echo "cgtrace: $(wc -l <"$T/qvm.txt") calls (QVM), $(wc -l <"$T/rust.txt") (Rust)"
if cmp -s "$T/qvm.txt" "$T/rust.txt"; then
	echo "cgtrace $B: identical"
	exit 0
fi
# "differ: byte B, line L", or "EOF on FILE after byte B, line L" (L the last
# line both have)
c=$(cmp "$T/qvm.txt" "$T/rust.txt" 2>&1 || true)
line=$(echo "$c" | sed -n 's/.* line \([0-9]*\).*/\1/p')
case $c in *EOF*) line=$((line + 1)) ;; esac
frame=$(head -n "$line" "$T/qvm.txt" | grep -c '^scene' || true)
echo "cgtrace $B: they part at call $line, frame $frame (- QVM, + Rust):"
diff <(tail -n +"$line" "$T/qvm.txt" | head -5) <(tail -n +"$line" "$T/rust.txt" | head -5) | cut -c1-400
exit 1
