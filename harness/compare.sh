#!/bin/bash
# Compare a capture against the reference capture frame by frame.
# usage: compare.sh REFRUN TESTRUN [THRESHOLD_DB]
# THRESHOLD_DB defaults to harness/threshold (set from the noise floor).
. "$(dirname "$0")/common.sh"
REF=$1 TEST=$2
T=${3:-$(sed -n 's/^psnr_db=//p' "$Q3H_ROOT/harness/threshold")}
S=home/baseq3/screenshots
q3h_tgacmp ${Q3H_VERBOSE:+-v} -t "$T" "$Q3H_OUT/$REF/$S" "$Q3H_OUT/$TEST/$S" | tee "$Q3H_OUT/$TEST/compare-$REF.txt"
exit "${PIPESTATUS[0]}" # tee would hide a FAIL from gate.sh
