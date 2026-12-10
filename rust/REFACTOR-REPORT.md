# Refactor report (2026-12-10)

The port (PORT-REPORT.md) was C written in Rust syntax. AUDIT.md planned
six phases to make it idiomatic. Phases 0–5 are done. Phase 6 (errors) is
left, plus the follow-ups below.

## State

`port/x64`, all checks green at each integration:

| Check | Result |
| --- | --- |
| `harness/fulltest.sh` (whole workspace, release) | 423 passed, 0 failed, 398 s (was 705 s; phase 5 deleted state-only and by-symbol tests) |
| gate, QVM modules and native Rust modules | PSNR min 51.437 dB (QVM cgame; native cgame 50.961, the known float difference of decision 2), maps 36/36, net both ways, download |
| ASan bot match (q3dm17) | PASS, no sanitizer reports |
| native bot match, all three modules native, baseq3 and Team Arena | PASS, no sanitizer reports |
| timedemo (Xvfb, QVM cgame), before/after each VM change | within noise (~350 fps) |

## What changed, by phase

| Phase | Done |
| --- | --- |
| 0 fixes | QVM Arc leak; bounds-checked QVM (pointer, length) syscalls; crash exit status; overbright via a gamma ramp applied at swap in q3vk; `Q3H_REQUIRE_PAKS=1` in fulltest |
| 1 delete | dead code, IPX/CD/journal, port scaffolding, the zlib port (miniz_oxide), jpeg-6's decompressor (a new safe decoder, q3jpeg-dec, pixel-exact on every shipped JPEG; the 5.3k-line compressor port stays for screenshots) |
| 2 one crate graph | `q3types` (frozen ABI types); Rust paths between crates; a `Host` interface instead of link-time upward calls; botlib as a Rust trait; native game modules statically linked (no .so, no dlopen) |
| 3 refactor-proof tests | internal-state comparisons off by default (`Q3H_STATE=1` for diagnosis), with output checks added wherever state was the only check; `q3testkit::golden!` for C-recorded goldens |
| 4 boundaries | `Vm` struct with bounds-checked arg access; msg/huffman on slices; renderer calls q3vk through a `Gl` trait (the 347-pointer qgl table gone); printf-style variadics as call-site macros over snprintf; modules get a Rust syscall function (no `VM_DllSyscall`); typed safe `trap_*` layers in game, cgame and ui; each module has its own q_shared statics again |
| 5 ownership | cvars as `CvarCell`s; every crate's globals moved into a few owned state structs, each in a `q3shared::global::Global` (no `static mut`): `ServerState` with a `Vec` of clients and `VecDeque` netchan queues, `Renderer`, `AasWorld` with a `Vec` per lump, `Game` with entity links as indices (`EntIdx`), `CgState`, the baseq3 UI's menus as an enum stack, Team Arena's `UiState`/`UiShared`, client/sound/console/keys/cinematic states, qcommon's cmd/cvar/fs/cm/vm/msg states |

Shipped code, then (AUDIT.md, 8c4a2dd) and now:

| | Then | Now |
| --- | --- | --- |
| `#[no_mangle]` | ~5,000 | 304 (mostly names id's C oracles call) |
| `static mut` | ~2,700 | 109 (ABI-shared: `g_entities`, vmCvars, `bg_itemlist`; the SDL audio thread's; the allocator; names C oracles read) |
| lines containing `unsafe` | ~8,500 | 5,637 (unchanged by phase 5: safe fns rose 1,210 → 1,422, but new entry wrappers offset it; see below) |
| naked-asm entry points in quake3 | 53 | 0 (only qcommon's abortframe for Com_Error) |
| net lines (all of rust/, tests included) | | −39.3k |

## Why most code is still `unsafe fn`

The globals are gone, but most functions still dereference raw pointers
*into* their own state, as the C did: `cg.snap`, centity/clientInfo
pointers, menu and item pointers, routing caches, hunk-allocated cm arrays.
A `&mut State` beside such a pointer would alias, so those crates take
their state at each use (or through a raw token) and stay `unsafe fn`.
The next lever, per crate, is those pointers becoming indices (as the
game's entity links and the server's sectors already are), and phase 6
(`Result` instead of longjmp), which then lets state be passed down as
`&mut` everywhere.

## Deferred, with what each is for

- Goldens and renderer golden frames (WIP: `wip/p3-d1-deferred`): before the
  renderer stops talking GL to q3vk.
- A QVM participant in the cgame lockstep (WIP: `wip/p3-a2-deferred`):
  needed before making native pmove/cgame floats match the QVM (your
  decision 2).
- Renderer step 2, building q3vk's `DrawState` directly instead of the GL
  emulation: needs the golden frames above first (every renderer
  differential test compares the GL call stream), and q3vk's draw state
  made public.
- qcommon's cm arrays as `Vec`s (they live in the hunk and keep a submodel
  pointer-difference quirk); uiInfo's arrays-with-counts in Team Arena.
- Remaining by-name links (q3platform/q3sdl/q3null → qcommon, q3sdl ↔
  renderer globals) and the fork's SDL C oracle (compare_sdl).
- build/refactor-followups.md has the full list.

One behaviour change in phase 5: a `.aas` file with a negative lump length
now fails with botlib's BLERR_CANNOTREADAASLUMP instead of an engine hunk
error.

## Questions for you

1. Phase 6 next (`Result<_, ComError>` from the leaves up, longjmp confined
   or gone), or the pointers-to-indices follow-up in a crate you want to
   work in first? Phase 6 is the larger one and unlocks plain `&mut`
   state everywhere.
