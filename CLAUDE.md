# Notes for agents

## Running jobs

This is a desktop machine (30 GB RAM, 16 cores). A runaway job once
OOM-killed the desktop session.

- Run every heavy job (cargo build or test, harness runs) inside
  `systemd-run --user --scope -q -p MemoryMax=12G -p MemorySwapMax=0 …`, one at a time.
- Run jobs in the foreground with a 600000 ms tool timeout, and wait for
  them. Don't background a job and poll its log with `until grep …; sleep`
  loops: polling cost agents more time than any build did.
- Every job should finish within 10 minutes. If one hits the timeout,
  don't rerun it in the background. Find out why it is slow and fix that.

## Checking a change

Incremental builds take seconds. The harness is the slow part:

- While iterating: `Q3H_NATIVE="ui cgame game" harness/gate.sh x64-vk quick`
  (about 30 s).
- Before landing: the whole gate, `harness/gate.sh x64-vk` (about a minute), and
  for game, bot or memory changes the ASan botmatch too (`harness/README.md`).
