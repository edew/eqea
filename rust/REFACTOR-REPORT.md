# Refactor report (2026-12-10)

The port (PORT-REPORT.md) was C written in Rust syntax. AUDIT.md planned
six phases to make it idiomatic. Phases 0–4 are done, plus the cross-cutting start of 5 (cvars). The
rest of 5 (ownership) and 6 (errors) is best done crate by crate where
you want to iterate.

## State

`port/x64`, all checks green at each integration:

| Check | Result |
| --- | --- |
| `harness/fulltest.sh` (whole workspace, release) | 486 passed, 0 failed, ~450 s (was 705 s) |
| gate, QVM modules and native Rust modules | PSNR min 51.437 dB, maps 36/36, net both ways, download |
| ASan bot match (q3dm17) | PASS, no sanitizer reports |
| native bot match, all three modules native | PASS |
| timedemo (Xvfb, QVM cgame), before/after each VM change | within noise (~350 fps) |

## What changed, by phase

| Phase | Done |
| --- | --- |
| 0 fixes | QVM Arc leak; bounds-checked QVM (pointer, length) syscalls; crash exit status; overbright via a gamma ramp applied at swap in q3vk; `Q3H_REQUIRE_PAKS=1` in fulltest |
| 1 delete | dead code, IPX/CD/journal, port scaffolding, the zlib port (miniz_oxide), jpeg-6's decompressor (a new safe decoder, q3jpeg-dec, pixel-exact on every shipped JPEG; the 5.3k-line compressor port stays for screenshots) |
| 2 one crate graph | `q3types` (frozen ABI types); Rust paths between crates; a `Host` interface instead of link-time upward calls; botlib as a Rust trait; native game modules statically linked (no .so, no dlopen) |
| 3 refactor-proof tests | internal-state comparisons off by default (`Q3H_STATE=1` for diagnosis), with output checks added wherever state was the only check; `q3testkit::golden!` for C-recorded goldens |
| 4 boundaries | `Vm` struct with bounds-checked arg access; msg/huffman on slices; renderer calls q3vk through a `Gl` trait (the 347-pointer qgl table gone); printf-style variadics as call-site macros over snprintf; modules get a Rust syscall function (no `VM_DllSyscall`); typed safe `trap_*` layers in game, cgame and ui; each module has its own q_shared statics again |
| 5 (started) | all 229 `static mut x: *mut cvar_t` globals are `q3shared::CvarCell`s read through the safe `CvarRef` |

Shipped code, then (AUDIT.md, 8c4a2dd) and now:

| | Then | Now |
| --- | --- | --- |
| `#[no_mangle]` | ~5,000 | 340 (mostly names id's C oracles call) |
| `static mut` | ~2,700 | 1,046 |
| lines containing `unsafe` | ~8,500 | 5,637 (most code is still inside `unsafe fn`s; that falls as phase 5 moves each crate's globals into owned state) |
| naked-asm entry points in quake3 | 53 | 0 (only qcommon's abortframe for Com_Error) |
| net lines (all of rust/, tests included) | | −34.6k |

## Deferred, with what each is for

- Goldens and renderer golden frames (WIP: `wip/p3-d1-deferred`): before the
  renderer stops talking GL to q3vk.
- A QVM participant in the cgame lockstep (WIP: `wip/p3-a2-deferred`):
  needed before making native pmove/cgame floats match the QVM (your
  decision 2).
- Game unit tests that call internals by ELF symbol: before refactoring the
  game module's internals.
- Remaining by-name links (q3platform/q3sdl/q3null → qcommon, q3sdl ↔
  renderer globals) and the fork's SDL C oracle (compare_sdl).
- build/refactor-followups.md has the full list.

## Questions for you

1. **Which part do you want to iterate on first?** Phases 5 (globals into
   owned state) and 6 (`Result` errors instead of longjmp) are large; doing
   them in that crate first (renderer, cgame, server, ...) gets most of the
   benefit. The cross-cutting piece (cvars) is done.
2. Report the proptest 1.12 float-range bug upstream (asymmetric ranges can
   overshoot the low bound)? It needs your account; it is worked around here.
3. OK to keep two documented behaviour changes: q3jpeg-dec rejects
   CMYK/YCCK JPEGs (none in id's data), and a WAV larger than the temp hunk
   now loads instead of ERR_DROP.
4. A GPU timedemo on your desktop after phase 4 (the Xvfb numbers are
   unchanged; the last GPU run was 944.5 fps).
