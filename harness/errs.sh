#!/bin/bash
# Compile errors of the workspace, grouped by file: the fan-out's to-do list.
# usage: errs.sh [FILE-OR-CRATE-SUBSTRING]   (no argument: a count per file)
#        errs.sh --done                      (the safe-Rust done-check)
# Runs `cargo check --workspace` under the machine's memory cap.
cd "$(dirname "$0")/../rust" || exit 2
if [ "${1:-}" = --done ]; then
	for d in q3types q3shared q3cgame q3cgame-mp q3bg q3game q3game-mp q3ui q3ui-mp q3uishared q3botlib qcommon q3renderer q3platform q3host q3cl q3sv q3sdl q3client q3server q3vk; do
		[ -d "$d" ] || continue
		src="$d"; [ "$d" = q3cgame-mp ] && src=q3cgame
		f=no; grep -rq 'forbid(unsafe_code)' "$d/src/lib.rs" "$d/src/main.rs" 2>/dev/null && f=yes
		u=$(grep -rwE 'unsafe' "$src" --include=*.rs | grep -v '^[^:]*:[0-9]*:\s*//' | wc -l)
		p=$(grep -rE '\*(const|mut) ' "$src" --include=*.rs | grep -v '^[^:]*:[0-9]*:\s*//' | wc -l)
		s=$(grep -rF "&'static mut" "$src" --include=*.rs | wc -l)
		printf '%-14s forbid=%-3s unsafe=%-5s rawptr=%-5s static_mut=%s\n' "$d" "$f" "$u" "$p" "$s"
	done
	exit 0
fi
out=$(flock /tmp/q3-heavy.lock systemd-run --user --scope -q -p MemoryMax=12G -p MemorySwapMax=0 \
	cargo check --workspace --message-format=json 2>/dev/null)
echo "$out" | python3 -I -c '
import sys, json, collections
filt = sys.argv[1] if len(sys.argv) > 1 else ""
by = collections.defaultdict(list)
seen = set()
for line in sys.stdin:
    try: m = json.loads(line)
    except ValueError: continue
    if m.get("reason") != "compiler-message": continue
    d = m["message"]
    if d["level"] != "error" or not d["spans"]: continue
    sp = next((s for s in d["spans"] if s["is_primary"]), d["spans"][0])
    key = (sp["file_name"], sp["line_start"], sp["column_start"], d["message"])
    if key in seen: continue
    seen.add(key)
    by[sp["file_name"]].append((sp["line_start"], d["code"]["code"] if d["code"] else "", d["message"]))
files = {f: v for f, v in by.items() if filt in f}
if not filt:
    for f, v in sorted(by.items(), key=lambda kv: -len(kv[1])):
        print("%5d %s" % (len(v), f))
    print("%5d total errors in %d files" % (sum(len(v) for v in by.values()), len(by)))
else:
    for f, v in sorted(files.items()):
        print("== %s (%d)" % (f, len(v)))
        for ln, code, msg in sorted(v):
            print("  %d %s %s" % (ln, code, msg[:150]))
    print("%d errors" % sum(len(v) for v in files.values()))
' "${1:-}"
