# Notes for agents

## Running jobs

This is a desktop machine (30 GB RAM, 16 cores). A runaway job once
OOM-killed the desktop session.

- Run every heavy job (cargo build or test, harness runs) as
  `job run -s heavy -- …`: one at a time, memory-capped, killed at 10
  minutes. `cargo check` and `harness/errs.sh` are not heavy: run them plainly.
- Every job should finish within 10 minutes. If one hits the limit,
  find out why it is slow and fix that.

## Checking a change

Incremental builds take seconds. The harness is the slow part:

- While iterating: `Q3H_NATIVE="ui cgame game" harness/gate.sh x64-vk quick`
  (about 30 s).
- Before landing: the whole gate, `harness/gate.sh x64-vk` (about 6 minutes), and
  for game, bot or memory changes the ASan botmatch too (README.md).
