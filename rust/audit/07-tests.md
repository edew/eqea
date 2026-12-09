# Audit 7: verification infrastructure (q3ref* oracles, engine tests/, upstream-patches/, harness/)

Scope: rust/q3ref, q3ref-{botlib,cgame,client,game,jpeg,platform,renderer,server,ui};
tests/ of qcommon, q3cl, q3sv, q3botlib, q3renderer, q3jpeg, q3platform, q3sdl, q3null
(and q3headers); upstream-patches/; harness/. Read-only; nothing was built or run.
"Checked" = read in the source or counted with grep/wc. "Inferred" = my judgement.

## 0. Headline numbers (checked)

### Lines

| Part | Lines | Notes |
| --- | ---: | --- |
| Engine crates' tests/ (10 crates) | 35,040 .rs | qcommon 10,386; q3cl 8,332; q3renderer 6,020; q3sv 3,792; q3botlib 2,325; q3platform 1,568; q3jpeg 1,525; q3sdl 918; q3null 123; q3headers 51 |
| Oracle crates (q3ref*), all files | 64,277 | q3ref-game 29,402 (tests 21,682 .rs + 4,805 .in/.py); q3ref-cgame 14,017; q3ref-ui 7,029; q3ref-renderer 2,670; q3ref 2,509; q3ref-platform 2,060; q3ref-jpeg 1,975; q3ref-botlib 1,647; q3ref-server 1,496; q3ref-client 1,472 |
| of which build.rs | 1,715 | about 715 of it is ten copies of the same copy-and-patch logic (B1) |
| of which hand-written C (shims, support, wrappers) | 6,307 | renderer support.c 1,249; server support.c 557; client shim.c 458; q3ref shim.c 404 ... |
| of which generated | ~20,500 | lockstep fields.rs 9,174 (game 5,157 + cgame 4,017); layout.c 4,410; layout_*.in 3,704; rename.h 3,178 |
| ub-patches/ (5 oracles) | 1,042 | 31 patches |
| upstream-patches/ | 2,810 | 55 patches; 1,193 of it is platform/04-10 (the fork's own SDL3/Vulkan C) |
| harness/ | 1,303 + README 183 | 12 shell scripts + tgacmp.rs |
| **Total verification code** | **~103,000** | against ~254,000 lines of shipped Rust (0.41:1) |

### Tests (checked by `#[test]` count, proptest fns included; fulltest reports 455 with in-src units)

| Crate | Tests | Kind (my classification, see F) |
| --- | ---: | --- |
| q3renderer | 105 | 50 GL-call-log only; 55 also compare whole state (`state::compare_state`: hunks word for word, `tr`, the world) |
| q3cl | 95 | all 95 also compare cls/cl/clc/con/keys byte for byte |
| qcommon | 73 | 40 outputs only (q_shared, msg, md4/huffman); 33 also internal state (cvar table and hash chains, cmd buffer, zone/hunk bytes, clipMap_t, vm_t, unzip stream, file handles) |
| q3ref-game | 61 | 3 lockstep (syscalls + every gentity/gclient/level field); 10 bg; 42 unit tests calling internal functions by ELF symbol; 2 layout; ... |
| q3platform | 32 | returns + globals written + logs |
| q3botlib | 20 | 3 through GetBotLibAPI (behavioural + allocation log); 17 on l_*.c internals |
| q3sdl | 17 | event queues + logs (against the fork's own C, see C5) |
| q3jpeg | 12 | 10 pixels/bytes + cinfo fields + allocation order; 1 layout; 1 #[ignore] informational |
| q3sv | 9 | packets/prints + "their own state with the pointers made comparable"; 1 layout |
| q3ref-cgame | 9 | 2 lockstep; 5 units by symbol; 2 layout |
| q3ref-ui | 2 | lockstep: syscalls + every global by the C's DWARF |
| q3null 2, q3ref-renderer 2, q3headers 1 | 5 | |

Summary of coupling (approximate, my classification): about **112 tests (26%)** assert only on
outputs (returns, buffers, bytes, logs, syscall/GL streams); about **250 (57%)** assert on
outputs **and** on internal state (globals, struct fields, allocator bytes); about **64 (15%)**
call internal functions by name/ELF symbol; **6** are pure layout checks. In other words almost
every differential test would fail on a pure refactor of internal representation even when
behaviour is unchanged, but in most of them the state assertions are a separable add-on.

### Time and memory (checked: build/harness-out/heavy-peaks.tsv, 1,041 jobs, 2026-12-08 21:06 to 2026-12-09 11:00; plus land logs)

- Full suite: `harness/fulltest.sh` (release, workspace): 455 tests, 535 s (PORT-REPORT; its own
  fulltest.txt/log are not on disk any more).
- Per binary, dev profile (build/code-headers-land.log, 20 crates, 1,774 s of test time; and
  build/harness-out/land-qcommon-reset.log): q3ref-game lockstep 472-478 s (alone ~27% of all
  test time); compare_shader 225 s; compare_maps 208 s; compare_bsp 149 s; compare_cmd 156 s;
  compare_cm 111 s; q3botlib compare_api 108 s; bg 75 s; compare_server 72 s; compare_unzip 70 s;
  compare_main 69 s; compare_files 62 s. Everything else < 50 s; 30+ binaries < 5 s.
- Heavy jobs (median / max wall incl. build, peak memory): cgame lockstep 84 / 211 s, 1.1 GB;
  game lockstep 32 / 289 s, 1.2 GB; ui lockstep 13 / 76 s; `-p q3renderer` 317 / 784 s, 2.4 GB;
  `-p q3game -p q3ref-game` 366 / 657 s, **4.2 GB** (largest peak in the log); `-p q3ref-cgame`
  2.6 GB; gate.sh 131 / 670 s, 1.5 GB; botmatch.sh ~610 s (5-minute match), 0.9 GB; maps.sh
  94 s; net.sh 68-133 s; workspace `cargo check --all-targets` up to 2.2 GB.

## A. Necessary complexity (brief)

- **Live C oracles** (id's C from upstream/ + patches, compiled per crate) are what makes DOF 6
  possible at all; id's 1.32c binaries in the harness are what makes DOF 1, 2 checkable
  end to end (avidemo PSNR vs `ref-a`, maps warnings vs `maps-ref`, net.sh both directions,
  download.sh). Keep both.
- **upstream-patches/** general + botlib/cgame/client/q3_ui/qagame/server/renderer: mostly x64
  fixes needed to compile id's C on x86-64 at all (offsetof for `(int)&((T*)0)->f`,
  `long`->`int` hashes, `intptr_t` syscall ABI, zone/hunk alignment, Q_rsqrt type pun) plus the
  fork's deliberate behaviour (files.c download fix server/01, hunkMegs 128 = 14, r_glDriver
  vulkan renderer/06, botlib move/strcpy fixes). As long as any oracle is compiled they stay.
- **ub-patches/**: the oracle side of "where the C is undefined, the port takes a defined
  choice". Needed while the C is a live oracle; 12-cgame-qvm.patch (QVM float/rand emulation)
  is directly about DOF 4.
- **Module lockstep hosts** (q3ref-game/cgame/ui tests/lockstep/host*.rs, 7,334 lines): a fake
  engine that speaks the vmMain/dllEntry + syscall ABI to both C and Rust modules. The syscall
  stream comparison is the right abstraction (it is DOF 3's ABI) and survives any refactor of
  module internals. The QVM participant (LOCKSTEP_QVM=1, q3ref-game/tests/lockstep/qvm.rs)
  runs id's shipped qagame.qvm under the same host.
- **compare_vm's frozen interpreter** (qcommon/tests/vm_checked/mod.rs, 640 lines): the oracle
  for malformed/hostile .qvm programs, where id's C is undefined. Needed for DOF 3 safety.
- **harness/** (1,303 lines) is already behavioural and refactor-proof. heavy.sh/land.sh/
  wt-new.sh are process infrastructure for parallel agents on one desktop (memory caps were
  necessary: memory note about an OOM).

## B. Unnecessary complexity

B1. **Ten copies of the oracle tree builder.** Every q3ref*/build.rs re-implements
`patched_files()` / `patches()` / copy upstream files / run `patch -p1 --fuzz=0` / apply
ub-patches: q3ref/build.rs:54-105, q3ref-botlib 36-102, q3ref-cgame 25-103, q3ref-client
45-114, q3ref-game 22-85, q3ref-jpeg 36-109, q3ref-platform 34-110, q3ref-renderer 37-118,
q3ref-server 34-114, q3ref-ui 31-112: ~715 lines. `q3headers::tree(out, keep)`
(rust/q3headers/src/lib.rs:78-120) already does exactly this generically; the oracles predate it.
In q3ref-server/build.rs:91-116 the same 10-line `Command::new("patch")` block appears twice in
one function. (checked)

B2. **Same ub-patch three times**: q3ref-{game,cgame,ui}/ub-patches/01-game-q_shared.c.patch are
byte-identical (md5 31b17dbe...): the Info_RemoveKey memmove. Meanwhile q3ref (which also
compiles q_shared.c) does not patch it and instead keeps those inputs out of the generators
(compare_q_shared.rs header): two policies for the same UB. Patch numbering also collides
(game: two `11-`, cgame: two `05-`). (checked)

B3. **Duplicated test plumbing across crates** (checked by diff): lockstep/native.rs
(ELF symtab loader) game vs cgame differ in 34 of 356 lines; walk.rs game vs cgame 98 of 441;
genfields.py ×2; src/syscall.c ×3 (22 lines differ), crash.c ×2, botprint.c ×2; q3ref-ui has
its own DWARF-driven variant (dwarf.rs + state.rs, 1,116 lines) of the same job. The Steam pak
discovery path is copy-pasted in 18 files (`{HOME}/snap/steam/...`, e.g.
q3botlib/tests/common/mod.rs:66, qcommon/tests/compare_vm.rs:769,
q3ref-game/tests/lockstep.rs:301), plus harness/common.sh:16.

B4. **Checked-in rename headers** (3,178 lines of `#define X ref_X`, regenerated by hand with
gen-rename.sh + nm on objects you build by hand: q3ref-server/gen-rename.sh:4-8). They exist
because C and Rust are linked into one test binary under the same C names. The module oracles
already avoid this by building a .so and dlopen'ing it with RTLD_LOCAL|RTLD_DEEPBIND
(q3ref-game/botlib-so/src/lib.rs:1-7, lockstep/native.rs).

B5. **Hybrid oracles: C linked against the Rust port.** q3ref-client and q3ref-server depend on
rust/qcommon (Cargo.toml `[dependencies] qcommon`); "the engine the C calls (Cvar_*, MSG_*,
CM_*) is the Rust qcommon, shared with the port" (q3ref-server/build.rs:16-19,
q3ref-client/src/lib.rs:10-11). q3ref-platform's `sdl` feature links Rust q3vk into the C
oracle. q3ref's cm build shares q_math.c unrenamed with the port (q3ref/build.rs:146-148).
q3ref-renderer compiles C jpeg-6 unprefixed and *the Rust q3renderer under test calls it*,
because q3renderer reaches jpeg through unresolved `extern "C"` jpeg_* symbols
(q3renderer/src/tr_image.rs:1549; q3renderer has no q3jpeg dependency). And
q3ref/src/shim_rust.c supplies Sys_*/CL_* C symbols the Rust qcommon calls. These were the
right call while half the engine was C; now they tie the oracles to the port's `#[no_mangle]`
link names (see F2).

B6. **Test hooks in production code**: qcommon/src/common.rs:2579 `Com_InitMemoryForTests`,
:2599 `Hunk_ClearForTests` (both `#[no_mangle] extern "C"`), files.rs:2248-2313 (4 fns),
cvar.rs:56, cmd.rs:82, :99. All exist only to reset or peek at `static mut` state.

B7. **Oracles are default workspace members.** rust/Cargo.toml has no `default-members`, so
`cargo build`/`cargo check --workspace` compiles all ten C oracles (23 renderer + 36 jpeg +
2×qagame + 2×cgame + 2×ui + client + server + platform + botlib C files) on every refactor
loop.

B8. **Stale text from the transitional period** (checked): "Built as CMakeLists.txt builds..."
in 9 build.rs headers (CMake is gone); q3ref-renderer/build.rs:14 cites `tests/patched.rs`,
which no longer exists; q3ref-game/tests/g_client_units.rs:2-4 and ai_units.rs:41-46,
ai_dmq3_units.rs:24 say "still C in the Rust module"; q3ref-ui/tests/lockstep/state.rs:5-9
documents a lookup branch for "a static of a file not yet ported (C in the Rust module)", which
can no longer occur; q3headers/src/lib.rs:15-17 claims no file is patched twice, but
12- and 14-qcommon-common.c.patch both patch common.c (harmless: applied in order).

B9. **Tests skip silently without paks.** 42 test files return early with an eprintln when
pak0/missionpack paks are missing (e.g. "pak0.pk3 not found (Q3H_PAKS): lockstep skipped" ×8).
On a machine without the Steam install, fulltest would "PASS" with most of the map, botlib,
renderer and lockstep coverage gone.

## C. Removable without losing a degree of freedom

| # | What | Where | Size | Why nothing is lost |
| --- | --- | --- | ---: | --- |
| C1 | Copy-and-patch logic in 10 build.rs -> `q3headers::tree(out, keep)` + an extra `ub` dir argument | q3ref*/build.rs (ranges in B1) | -600 | Same patched tree; verifiable by diffing OUT_DIR/oracle/code before/after once |
| C2 | Triplicated ub-patch -> one shared `ub-patches/common/` applied by all module oracles | q3ref-{game,cgame,ui}/ub-patches/01-game-q_shared.c.patch | -40 | Identical content |
| C3 | q3jpeg crate_compare (step-5 decision experiment, asserts nothing, `#[ignore]`) and its 3 dev-deps (jpeg-decoder, zune-jpeg, zune-core) | q3jpeg/tests/crate_compare.rs:1-8, q3jpeg/Cargo.toml:30-35 | -100, 3 deps | Informational only; the decision is recorded in PORT-REPORT |
| C4 | Oracle/harness smoke tests subsumed by bigger ones: q3ref-renderer/tests/oracle_smoke.rs (oracle determinism), q3renderer/tests/compare_init.rs ("smoke test of the C-against-Rust harness") | | -180 | compare_maps/compare_api start, draw and shut down both renderers on every map |
| C5 | The fork's own SDL3/Vulkan C as an oracle: upstream-patches/platform/04 (linux_qgl), 06-10 (qvk.h, sdl_local.h, sdl_glimp.c, sdl_input.c, sdl_snd.c), q3ref-platform's `sdl` feature (rename_sdl.h 385, shim_sdl.c 126, *_ref.c, linux_qgl_ref.c 369), q3sdl/tests/compare_sdl.rs 918 | | ~ -2,900 | This C is not id's: it was written by the fork on 2026-12-07 (d2e8d59) and ported the next day (b2510ec). It is no authority for any DOF; DOF 5 (SDL3, Vulkan) is checked by the gate (validation errors, frames, input/sound check in PORT-REPORT). Replace with a few small behavioural tests (SDL keycode -> K_* table golden, event -> Sys_QueEvent translation, audio format negotiation) |
| C6 | Dead/stale branches and comments (B8) | | ~ -40 | |
| C7 | After goldens exist (G4): the `*_for_tests` hooks (B6) as the refactor removes the globals they reset | qcommon/src | -60 | Owned state replaces resets |
| C8 | Layout tests for structs that are not an ABI: keep only structs that cross the QVM/native-module syscall ABI, the wire, demos or files. In q3ref-game/tests/layout_base.in 57 structs / 908 fields: ~20 are ABI (sharedEntity_t, entityShared_t, entityState_s, playerState_s, usercmd_s, trajectory_t, gameState_t, vmCvar_t, trace_t, cplane_s, markFragment_t, orientation_t, glyphInfo_t/fontInfo_t, qtime_s, pc_token_s, the bot_* structs passed through trap_Bot*, plus gentity_t/gclient_t *prefixes*); ~37 internal (bot_state_s, level_locals_t, clientPersistant_t, pml_t ...). In q3ref-cgame 34 structs: ~6 ABI (snapshot_t, refEntity_t, refdef_t, polyVert_t, poly_s, glconfig_t), ~28 internal (cg_t, cgs_t, centity_s, menuDef_t ...). q3jpeg/tests/layout.rs (366 lines, 334 offset checks) only matters while jpeg is reached through C link names (B5) | layout_*.in, layout.c | ~ -5,000 generated | Internal layout is not a DOF; it only had to match while C and Rust shared the structs |

Not removable (trade-offs, flagged): deleting any live oracle crate, or the state comparisons
without goldens to replace them, loses DOF 6 for that subsystem (you can no longer tell a
refactor regression from a C-compatible change). Deleting LOCKSTEP_QVM loses the only
automated native-vs-QVM comparison (DOF 3/4).

## D. Rewrites (of the verification code itself)

D1. **Oracle-as-.so for the engine oracles** (deep, L). Build each engine oracle as a
self-contained C shared object (id's qcommon C + the subsystem + its shim, original names),
loaded with dlopen(RTLD_LOCAL|RTLD_DEEPBIND) exactly as q3ref-game/botlib-so and the module
oracles already are. Deletes: the 10 rename.h (3,178 lines) + gen-rename.sh scripts, crename.h,
shim_rust.c, the `-include rename.h` builds, and all hybrid links (B5). Trade-off: q3ref-client
and q3ref-server would run on C qcommon instead of sharing the Rust one, so a client difference
could in principle come from qcommon; qcommon is itself proven equal, so this is acceptable.
Test code then reaches the oracle by `dlsym`, not by link name: tests stop caring whether the
port exports `#[no_mangle]` names.

D2. **Shared test-support crate** (`q3testkit`, M): pak discovery with a
`Q3H_REQUIRE_PAKS=1` switch that turns the 42 silent skips into failures (set it in
fulltest.sh); output/log capture; ELF/DWARF symbol loader (one of native.rs ×3); walk/field
normaliser; proptest helpers; the oracle tree builder (C1). Mechanical.

D3. **Make state comparison a mode, not a default** (S for lockstep, M for engine tests).
Lockstep already has LOCKSTEP_STATE=op|frame / call|step (q3ref-game/tests/lockstep.rs:1348,
q3ref-cgame/tests/lockstep.rs:1568, q3ref-ui/tests/lockstep.rs:736, lockstep_mp.rs:1053) but no
`none`. Add `none` and make it the default once module internals start moving; keep `op` for
diagnosis. In the engine tests, the state asserts are interleaved with output asserts
(e.g. qcommon/tests/compare_cvar.rs:536-554: return, output, then count, modified flags, list
head, whole table snapshot, vmCvar bytes); factor them behind one `STATE` flag per file.

D4. **Goldens recorded once from the C** (M). For pure, deterministic functions, record
(input, output) vectors from the existing generators with the C oracle and store them
compressed under tests/golden/: q_shared/q_math (bits), Info_*, COM_Parse, msg/huffman
bit streams and delta encoding (protocol 68 bytes), md4, cm traces on the generated and
shipped maps, vm_interpreted on the generated programs (return, syscalls, image hash), unzip
entries/bytes, jpeg decode/encode hashes on all 1,132 shipped JPEGs, renderer GL logs per map
view (hash + first-diff on demand). Store inputs explicitly, not proptest seeds (seed -> input
depends on proptest version and strategy code). The C oracle stays, built on demand, to
re-record and to diagnose a golden mismatch.

D5. **Renderer: frames before GL logs** (M). The 50 GL-log tests and the 55 state tests pin
the GL-emulation seam (recording qgl, q3ref-renderer/src/support.c:192-474) and the C's
`tr`/hunk layout. Before the renderer stops talking GL to q3vk, record golden frames from the
current renderer on lavapipe (bit-deterministic per harness README: ref vs ref 630/630
identical on llvmpipe) for compare_maps' scenes, and keep avidemo PSNR in the gate.

## E. unsafe (in the verification code)

Not the target of the refactor, but measured (checked, grep `unsafe` lines in tests/):
q3ref-game tests 1,020 (fields.rs alone 328), q3cl 258, q3sv 118, q3renderer 141,
qcommon 214, q3ref-cgame 202, q3ref-ui 100, q3platform 47, q3sdl 39, q3botlib 58. Causes:
(1) FFI to the oracle (`extern "C"` blocks: 336 names declared in q3cl's tests alone, 43 of
them the port's own unprefixed symbols), dlopen/dlsym; (2) reading and resetting the port's
`static mut` globals (q3cl tests declare 150 `static mut` externs; `addr_of_mut!` on port
globals in 30+ files); (3)/(4) raw struct bytes (`bytes_of`, `from_raw_parts` over repr(C)
structs). Class (2) disappears with the engine's globals; class (1) shrinks to a single dlsym
layer with D1; class (3) goes with D3/D4. Expect test-side unsafe to fall by roughly
two thirds once state comparison is optional and oracles are .so files; the rest is inherent
to calling C.

## F. Test coupling: what breaks under the refactors other audits will propose

F1. **Internal state comparisons** (the ~250 "outputs + state" tests). Breaks on: any change
of a global into an owned struct, any field reorder/rename/type change, any change in
allocation pattern. Concretely:
- qcommon: compare_cvar (cvar_indexes array, hashNext/next pointers as indexes,
  cvar_numIndexes, cvar_modifiedFlags: compare_cvar.rs:186-221, 524-548), compare_common (zone
  and hunk compared byte for byte as offsets: allocator layout), compare_cm (clipMap_t after
  load), compare_vm (vm_t, jump table), compare_unzip (stream state after every read),
  compare_files (`handle_for_tests` internals), compare_cmd (cmd_text buffer).
- q3cl: every file compares cls/cl/clc/con/keys/history/sound globals byte for byte
  (`assert_same(&p_con, &ref_con)`, compare_console.rs:220-222; imports like
  `q3cl::cl_main::{cl, clc, cls}` at compare_console.rs:41).
- q3sv: "their own state with the pointers made comparable" (compare_server.rs:1-5).
- q3renderer: compare_bsp/shader/image via `state::compare_state` (hunks word for word, `tr`,
  `*tr.world`) and `extern "C" { static mut tr, backEnd, tess, glState, glConfig }`
  (q3renderer/tests/common/mod.rs:36-43).
- q3jpeg: cinfo fields and allocation sizes/order at each stage.
- Module lockstep: every gentity_t/gclient_t/level_locals_t field (fields.rs 5,157 lines,
  generated from the Rust header modules), every cgame global, every ui global and static by
  the C's DWARF matched to the Rust symbol `<crate>::<file>::<name>` (q3ref-ui state.rs:10-11).
  Moving a ui static into a struct, or renaming a Rust file, breaks the match.
All of these can move to the behavioural level by dropping the state half (D3); the output
half (returns, buffers, logs, syscalls, packets) stays valid as long as the behaviour does.

F2. **C link names (`#[no_mangle]`)**. Breaks when the port stops exporting id's C names:
the hybrid oracles (q3ref-client/server link Rust qcommon's Cvar_*/MSG_*/Cmd_*/CM_*;
q3ref-platform links q3vk's qgl entry points; q3ref/src/shim_rust.c provides Sys_* for the
Rust qcommon), every test `extern "C"` block naming port symbols (q3cl 43, q3renderer 11,
qcommon 10 incl. `Com_InitMemoryForTests`, q3botlib 7, q3ref-game 74), and the renderer->jpeg
link seam (B5). D1 removes this class.

F3. **Internal functions by name** (the 64 unit tests). q3ref-game's units look up ~198
distinct function/global names by string through the module's ELF .symtab, Rust names
matched by the last path component of the legacy-mangled symbol (lockstep/native.rs header):
G_Damage, FireWeapon, BotMatch_*, Blocked_Door ... with C signatures
(`f::<unsafe extern "C" fn(*mut BS)>`) and C struct types (bot_state_t, gentity_t). Any
rename, signature change (`&mut BotState` instead of `*mut bot_state_t`), method-ification,
inlining or generic makes them fail ("missing symbol"). q3ref-cgame units 10 names,
q3ref-ui 13. q3botlib compare_l (17) calls l_*.c internals through Rust paths. These are
the most refactor-hostile tests; their behaviour is also covered by the lockstep at the
syscall level (ai_units, g_*_units were added to reach coverage the lockstep misses:
bot AI 72.9%/73.5%).

F4. **Layout tests**: layout_baseq3/missionpack (game, cgame), q3jpeg layout.rs,
q3sv layout test, qcommon struct_sizes.rs (src). Breaks on any internal struct change; keep
only the ABI subset (C8).

F5. **The GL seam**: q3renderer's 105 tests all go through the recording qgl in
q3ref-renderer/src/support.c; a renderer that calls Vulkan directly breaks all of them (D5).

F6. **The native module C ABI** (the open question). Every module test loads the Rust
module as a cdylib and drives it through vmMain/dllEntry with the C syscall ABI, the same way
as the C oracle. If the engine<->native-module boundary becomes a Rust interface:
- Keeping id's C ABI for native modules lets the lockstep keep driving C oracle and Rust module
  through one host, unchanged; it costs the vmMain/dllEntry exports in six module crates, the
  intptr_t varargs syscall marshalling, Sys_LoadDll's .so path for third-party native mods,
  and the `#[no_mangle]` surface the units rely on.
- With a Rust interface, the hosts (7,334 lines) need a second front end: the C oracle still
  needs the C ABI (it is C), the Rust module would be driven through the trait, and the two
  streams normalised to the same `Rec`. The units (F3) would call the trait/public API
  instead of dlsym. The QVM path (and LOCKSTEP_QVM) is unaffected either way. Verification
  cost of the switch: M (one adapter per host), and it removes the need for the Rust module
  to export C symbols at all. (Inferred.)

F7. **What survives any refactor unchanged** (behavioural): harness gate (avidemo PSNR vs
id's 1.32c capture, maps warnings vs reference, net.sh both directions with id's binaries,
download.sh), botmatch.sh (ASan, frags), Team Arena maps/CTF, timedemo frame count;
compare_q_shared / compare_msg / md4-huffman outputs; the syscall half of every lockstep;
GL-log tests until the GL seam goes; jpeg pixel/byte equality; q3botlib compare_api through
GetBotLibAPI (minus its allocation log).

Gap found (DOF 4): no automated test compares the native Rust modules with the QVMs
bit for bit. LOCKSTEP_QVM is diagnostic (q3ref-game/tests/lockstep.rs:121-129: the QVM
"parts from the C early in every case", 1 ulp in a pmove trace, bg_lib rand, `%5.2f`
padding), and q3ref-cgame's lockstep has no QVM participant. Native/QVM parity is checked only
by gate PSNR (native cgame 50.96 dB vs 50 dB bar) and frag counts.

## G. Recommendations, ranked by payoff over effort

1. **State comparison off by default, behaviour on** (D3). Add LOCKSTEP_STATE=none and a
   per-file STATE flag in the engine differential tests; run state mode only for diagnosis.
   Effort S (lockstep) to M (engine tests, ~20 files). Risk: some divergences show up later
   (as output differences or in the gate) rather than at the first changed field; low,
   since every observable must still match.
2. **One oracle tree builder** (C1, C2) via q3headers::tree, shared ub-patches, plus
   `default-members` excluding q3ref* (B7). Effort S. Risk: low (diff OUT_DIR trees once).
3. **Require paks in fulltest** (`Q3H_REQUIRE_PAKS=1`, D2's first piece). Effort S. Risk none;
   closes a silent-pass hole (B9).
4. **Goldens from the C for pure functions and data loaders** (D4): a no-C, no-paks quick lane
   of seconds, refactor-proof by construction; C oracles become on-demand. Effort M.
   Risk: goldens can be re-recorded to hide a regression; require a note per re-record.
5. **Cut scaffolding**: C3, C4, C5 (the fork's own SDL/qgl C and its oracle, ~2.9k lines),
   C6 stale text, then C8 internal layout tests as structs change. Effort S. Risk: C5 loses a
   line-level check of q3sdl; replace with 3-4 small behavioural tests first.
6. **Oracle-as-.so for the engine oracles** (D1): removes rename.h ×10, hybrid links and all
   coupling to `#[no_mangle]` names (F2), which unblocks removing exports in the engine.
   Effort L. Risk: medium (the client/server oracles change from hybrid to pure C; the
   harness code that pokes C statics through accessors needs dlsym).
7. **Close the DOF 4 gap**: a QVM participant in the cgame lockstep (demo and live-prediction
   cases; compare the refdef/renderer stream of native Rust cgame and cgame.qvm), reported as a
   bounded-difference test (e.g. vieworg within 1 ulp after SnapVector) rather than diagnostic.
   Effort M. Risk: needs a tolerance policy; today's float differences are known (PORT-REPORT
   follow-ups).
8. **Before renderer and module refactors, re-point their tests**: golden frames for the
   renderer (D5, M) and syscall-only lockstep plus trait/public-API units instead of ELF-symbol
   units for the game modules (F3, F6; M-L). Risk: the units' extra AI coverage must be kept by
   driving the same scenes through the public entry points.

### Proposed test pyramid for the refactor phase

| Tier | Runs | Content | Time (est.) |
| --- | --- | --- | --- |
| 0 quick | every change, no C, no paks | idiomatic unit tests + C-recorded goldens (q_shared, msg/huffman, md4, vm programs, cm on generated maps, cvar/cmd sequences: outputs only) | < 1 min |
| 1 data | per landing, paks required | goldens on shipped data: cm traces on 31+21 maps, jpeg hashes (1,132), botlib routes, renderer frames/GL-log hashes, four.dm_68 decode (protocol 68 snapshots), module lockstep syscall-only vs live C | 5-10 min (lockstep dominates: ~8 min dev today; release faster) |
| 2 gate | per integration | gate.sh vs id's 1.32c (PSNR, maps, net both ways, download), ASan botmatch, Team Arena maps + CTF | ~15 min (gate ~2-11 min + botmatch ~10 min) |
| 3 on demand | when a tier 0/1 golden differs, or a deliberate behaviour change | live C oracles with state comparison, LOCKSTEP_QVM, planted bugs | as today |
