#!/bin/bash
# Auto-download on a pure server (CVE-2006-2082): SERVERBUILD's q3ded with
# sv_allowDownload 1 runs a mod with a small pk3 of our own (every pak outside
# baseq3 counts as referenced). A CLIENTBUILD client must download it and
# join. Then clients ask for files that must be refused: path traversal,
# files that are not pk3s, id paks.
# usage: download.sh SERVERBUILD CLIENTBUILD RUNNAME
. "$(dirname "$0")/common.sh"
q3h_baseq3_only download.sh
SB=$1 CB=$2 RUN=$3
PORT=${Q3H_PORT:-$Q3H_PORT_SERVER}
O=$(q3h_fresh_home "$RUN")
rmdir "$O/home"
mkdir -p "$O/server/harnessmod" "$O/client/harnessmod"
SRVPID=
cleanup() {
	[ -n "$SRVPID" ] && kill "$SRVPID" 2>/dev/null || true
	q3h_cleanup
}
trap cleanup EXIT

python3 -I - "$O/server/harnessmod/zzharnessdl.pk3" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1], "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("scripts/arenas.txt",
        '{\nmap "q3dm17"\nbots "sarge"\nlongname "harness"\nfraglimit "10"\ntype "ffa"\n}\n')
PY

q3h_server "$SB"
( cd "$Q3H_BASE" && exec timeout -k 5 300 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" \
	+set fs_homepath "$O/server" +set logfile 2 +set dedicated 1 +set sv_pure 1 \
	+set sv_allowDownload 1 +set fs_game harnessmod +set net_port "$PORT" +set vm_game "$Q3H_VM_GAME" +map q3dm17 \
	) </dev/null >"$O/server/stdout.log" 2>&1 &
SRVPID=$!
SL=$O/server/harnessmod/qconsole.log
for i in $(seq 100); do
	grep -aq 'AAS initialized' "$SL" 2>/dev/null && break
	sleep 0.1
done

q3h_client "$CB"
q3h_display
n=0
client() { # EXTRA ARGS...
	n=$((n + 1))
	( cd "$Q3H_BASE" && timeout -k 5 90 "${Q3H_CMD[@]}" +set fs_basepath "$Q3H_BASE" \
		+set fs_homepath "$O/client" "${Q3H_CLIENT_CVARS[@]}" +set cl_allowDownload 1 \
		+set name "harness$n" +set net_port "$((PORT + 10))" \
		+connect "localhost:$PORT" "$@" ) >"$O/client/stdout-$n.log" 2>&1 || true
}
ok=1
pass() { echo "  ok   $*"; }
fail() { echo "  FAIL $*"; ok=0; }
echo "download $SB server <- $CB client ($RUN):"

client +wait 600 +quit
if cmp -s "$O/server/harnessmod/zzharnessdl.pk3" "$O/client/harnessmod/zzharnessdl.pk3"; then
	pass "referenced pk3 downloaded intact"
else
	fail "referenced pk3 not downloaded"
fi
grep -aq 'harness1^7 entered the game' "$SL" && pass "client joined after the download" ||
	fail "client did not join after the download"

# Each refusal drops the client, so one request per client.
for f in ../../../../../../etc/passwd baseq3/../../../../../../etc/passwd.pk3 \
	harnessmod/q3config.cfg baseq3/vm/qagame.qvm baseq3/pak0.pk3 BASEQ3/PAK8.PK3; do
	echo "wait 600; cmd download $f; wait 200; quit" >"$O/client/harnessmod/dl.cfg"
	client +set fs_game harnessmod +exec dl.cfg
	if grep -aq "beginning \"$f\"\|begining \"$f\"" "$SL" &&
		grep -aqE "\"$f\" (is not a referenced pk3, refused|cannot download id pk3 files)" "$SL" &&
		! grep -aq "clientDownload: .* \"$f\" completed" "$SL"; then
		pass "refused $f"
	else
		fail "not refused: $f"
	fi
done
kill -0 "$SRVPID" 2>/dev/null && pass "server still running" || fail "server died"
[ $ok = 1 ] && echo "result: PASS" || echo "result: FAIL"
[ $ok = 1 ]
