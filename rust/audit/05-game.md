# Audit 5: q3game, q3game-mp, q3bg (+ q3ref-game tests)

Scope: rust/q3game (41.3k lines in src/game), rust/q3game-mp (8-line lib.rs +
1-line build.rs), rust/q3bg (5.5k lines, not a crate: a directory of files
`#[path]`-included by six module crates), rust/q3ref-game (C oracle + 21.7k
lines of tests). Everything below was checked by reading/grepping unless
marked "inferred". No cargo was run.

## 0. How the code is put together (checked)

- `q3game/src/game/mod.rs` is the real crate root for both games: it
  `#[path]`-includes the q3bg files (mod.rs:40-47, 113-121) and glob
  re-exports every module (`pub use x::*` for ~55 modules) so C's global
  namespace resolves "as in C".
- `q3game-mp/src/lib.rs` is `#[path = "../../q3game/src/game/mod.rs"] mod game;`;
  `q3game-mp/build.rs` is `include!("../q3game/build.rs")`, which emits
  `cfg(missionpack)` when `CARGO_PKG_NAME == "q3game-mp"` (q3game/build.rs:7-12).
- q3bg files are compiled six times: q3game, q3game-mp, q3cgame, q3cgame-mp
  (all bg files), q3ui, q3ui-mp (q_shared_h, bg_public_h, surfaceflags_h,
  bg_misc). They are `#[path]`ed, not a crate, because (a) `cfg(missionpack)`
  differs per includer and (b) they call `Com_Error`/`Com_Printf`/
  `trap_SnapVector`/`rand` that each including module provides through
  `use super::*`.
- Crate roots carry `#![allow(dead_code, unused_imports, unused_unsafe, clippy::all)]`
  (q3game/src/lib.rs:5), so the compiler reports no dead code.
- Engine ABI actually used: `dllEntry` + `vmMain` only. Every other one of the
  973 `#[no_mangle]` items (q3game 935, q3bg 38) is exported for the tests
  (dlsym / ELF symtab) or for in-crate `extern "C"` declarations (below).

## A. Necessary complexity (brief)

- The module ABI: `dllEntry(syscall)` and `vmMain(cmd, 12 ints) -> intptr_t`
  (g_main.rs:252-310), int-encoded syscalls with PASSFLOAT (g_syscalls.rs,
  183 traps). Needed as long as native modules load through id's C ABI (open
  question, see section H).
- `repr(C)` with id's layout is required only for what crosses the syscall
  boundary: the `sharedEntity_t` prefix (`s: entityState_t`, `r: entityShared_t`)
  of each gentity at a module-chosen stride, the `playerState_t` prefix of
  each gclient at a stride (engine: q3sv/src/sv_game.rs:72-82, 237-241),
  `vmCvar_t` (engine writes it), `trace_t`, `usercmd_t`, `entityState_t`,
  `pc_token_t`, `qtime_t`, and the ~17 botlib structs passed through
  BOTLIB_* syscalls (bot_goal_t, bot_moveresult_t, bot_initmove_t,
  aas_entityinfo_t, aas_areainfo_t, aas_clientmove_t, aas_altroutegoal_t,
  aas_predictroute_t, bot_match_t, bot_consolemessage_t, weaponinfo_t,
  projectileinfo_t, bot_input_t, bsp_trace_t, bot_avoidspot_t,
  bot_entitystate_t, ...). **Not** ABI: the gentity tail, gclient tail,
  `level_locals_t`, `bot_state_t`, waypoints, activate goals, `gitem_t`,
  `pmove_t`, `pml_t`, cvar table, spawn tables. The QVM's own gentity_t is a
  different layout (4-byte pointers) and the engine copes via the stride, which
  proves the tail is free.
- Re-entrancy: the engine calls back into vmMain from inside syscalls:
  `trap_BotUserCommand` (ai_main.rs:1659, 1809) -> BOTLIB_USER_COMMAND ->
  SV_ClientThink -> GAME_CLIENT_THINK (q3sv/src/sv_game.rs:451-455,
  sv_client.rs:1402); `trap_DropClient` (g_active.rs:397, g_bot.rs:619) ->
  SV_DropClient -> GAME_CLIENT_DISCONNECT (sv_client.rs:560);
  `trap_SendConsoleCommand(EXEC_NOW, ..)` can reach GAME_CONSOLE_COMMAND
  (inferred). Any "one `&mut Game`" design must not hold borrows across these.
- `Com_Error` does not return: it longjmps through Rust frames back to the
  engine, then the engine calls GAME_SHUTDOWN into the same module.
  `panic = "abort"` is workspace-wide (rust/Cargo.toml). So no guards/RefCell
  borrows/owned heap values across any call that can error (PORTING.md).
- baseq3 vs Team Arena differences are real and wire-visible: STAT_* indices
  shift (bg_public_h.rs:232-258), weapon_t/MOD_*/EF_* enumerators,
  bg_itemlist contents (bg_misc.rs:64-66, 550-760), extra entity/client/level
  fields and cvars.
- pmove bit-exactness (DoF 4), see section D.3.

## B. Unnecessary complexity

### B.1 baseq3 vs missionpack: how it is expressed, and alternatives

424 `#[cfg]` attributes (365 `missionpack`, 59 `not(missionpack)`) across
q3game + q3bg; 478 mentions in total. Source is not duplicated; only build
products are. Options:

| Option | Effect | Verdict |
| --- | --- | --- |
| Status quo: two packages, one source, `cfg` from build.rs | Both .so in one `cargo build`; q3ref-game dev-depends on both | Keep |
| One package + cargo feature `missionpack` | Feature unification (resolver 2) means one cargo invocation cannot build both variants of one package; q3ref-game depends on both; xtask/tests need two invocations | Worse |
| Runtime flag (one .so for both) | ~424 cfg sites become branches; 83 uses of game-dependent constants (STAT_WEAPONS, STAT_ARMOR, WP_NUM_WEAPONS, MOD_GRAPPLE ...) become runtime lookups (they are array indices and match arms); private structs become the union of both; oracle is still two C builds | Not worth it: deletes 9 lines of q3game-mp and one build, adds risk to every stat access |

q3game-mp's trick of `include!`-ing q3game's build.rs and keying on
`CARGO_PKG_NAME` looks odd but is the cheapest correct form (a feature hits
the same unification problem). The only real smell is that `#[path]` makes q3bg's dependency on
the includer implicit (`use super::*` resolves Com_Error, trap_SnapVector,
rand); see C.6 for making that explicit.

### B.2 Transitional scaffolding left from the file-by-file port (checked)

- `extern "C"` declarations of the crate's own Rust functions, resolved at
  link time by `#[no_mangle]` (no type checking between declaration and
  definition): g_spawn.rs:147 (43 `SP_*` spawn functions), g_mover.rs:21
  (`G_ExplodeMissile`), g_svcmds.rs:22 (`ConcatArgs`), g_combat.rs:150
  (`static mut neutralObelisk`), ai_dmq3.rs:67 (`static mut bot_developer`),
  g_team.rs:62 (`PrintMsg`), ai_main_h.rs:394 (`BotAI_Print`,
  `BotAI_BotInitialChat`), g_local_h.rs:428-490 (`G_Printf`, `G_Error`,
  `G_LogPrintf`), q3bg/q_shared_h.rs:814 (`Com_Error`, `Com_Printf`). A
  signature drift here is silent UB.
- Dead declarations: g_local_h.rs:435-469 declares 10 functions that exist
  nowhere (UseHoldableItem, PrecacheItem, SetRespawn, Think_Weapon,
  ArmorIndex, G_TouchSolids, fire_blaster, InitClientPersistant,
  InitClientResp, G_SetStats): stale prototypes copied from id's g_local.h.
- 8 header modules with no items at all (only a doc comment): ai_chat_h,
  ai_cmd_h, ai_team_h, ai_vcmd_h, be_ai_char_h, be_ai_gen_h, be_ea_h,
  menudef_h (12-14 lines each); ai_dmnet_h has 1 item, ai_dmq3_h 5.
- Stale docs: mod.rs:17-19 ("While a C file is not ported it is compiled into
  the module (build.rs lists them)"); every `*_h.rs` header says "Functions
  are extern "C" until their C file is ported"; tests: g_utils_units.rs:7,
  g_client_units.rs:2, ai_dmq3_units.rs:24, ai_units.rs:41 describe modules
  that are "still C".
- botlib vtables in the game: botlib_h.rs:166-939 (~770 lines:
  `botlib_import_s`, `aas_export_s`, `ea_export_s`, `ai_export_s`,
  `botlib_export_s`) are never used by q3game; their only user is the
  lockstep test host (tests/lockstep/bots.rs:274-301, host.rs:557-558).
  22 of 49 constants in botlib_h are unused.
- 36 trap wrappers never called in the module (trap_AreasConnected,
  trap_BotLibTest, trap_PC_*, trap_EA_Move*, trap_TraceCapsule,
  trap_FS_Seek, trap_RealTime, ...), plus unused helpers (Distance,
  DistanceSquared, Vector4Copy, VectorNormalizeFast in q_shared_h;
  OtherTeamName, TeamColorString used only by tests). About 200 lines.

### B.3 C-isms without a reason left (checked counts, q3game unless noted)

- Every function is unsafe: 887 `unsafe extern "C" fn` + 64 `unsafe fn` vs 56
  safe fns in q3game; q3bg 20 + 58 vs 8.
- Pointer graph: 5,714 lines dereference a raw pointer `(*x)` (q3bg 645);
  570 lines mention `*mut gentity_t`, 240 `*mut bot_state_t`. gentity_s has
  10 entity pointer fields + client + item + 8 `char *` (g_local_h.rs:56-170).
- Vectors as pointers: q_shared.h's macros are `unsafe fn` on `*const vec_t`
  (q_shared_h.rs:671-790), 904 call sites in game+bg; ~2,700 lines contain
  `.as_ptr()`/`.as_mut_ptr()`/vec pointer types.
- Byte-offset field access: `G_Find(from, fieldofs, match)` with
  `FOFS` = `offset_of!` (g_utils.rs:186, g_spawn.rs:99-117, 17 offset_of! sites);
  spawn field table writes through `(ent as *mut u8).add(ofs)`.
- 7 callback slots per entity as `Option<unsafe extern "C" fn>` (think,
  reached, blocked, touch, use_, pain, die: g_local_h.rs:112-145); 72 distinct
  callbacks assigned at 93 sites; bot `ainode` fn pointer with 23 AINode/
  AIEnter functions; `ainode_is` compares fn addresses (ai_dmq3.rs:79).
- Hand-rolled containers: waypoint pool + intrusive doubly linked free list
  (ai_dmq3.rs:106-108, 2369-2430); activate-goal stack as linked list
  (ai_main_h.rs:100, 380); `botstates` as `[*mut bot_state_t; 64]` allocated
  from the bump allocator G_Alloc (ai_main.rs:32, 1373; g_mem.rs);
  `level.bodyQue` pointer ring; `nodeswitch: [[c_char;144];51]`.
- 22 function-local `static mut` caches, 12 of them `static mut maxclients`
  re-read from `sv_maxclients` (ai_chat.rs:47..305, ai_cmd.rs, ai_team.rs).
- C strings: 1,212 lines with `c"..."`/`c!()` literals (q3bg 447), 368
  libc-style string calls, 256 `Com_sprintf`/`va`/strcpy-family sites, 155
  string compares, 61 atoi/atof; 401 variadic print call sites
  (G_Printf/Com_Printf/Com_Error/G_Error/BotAI_Print/PrintMsg/...) through
  `q3shared::variadic!` naked-asm entry points that the crate then calls back
  through C varargs (g_main.rs:315-400, g_team.rs:62/163, ai_main.rs:107/134).
- 8 per-file copies of the same index->pointer helper (`g_ent`, `g_entity`,
  `ent_at`, `client_at`, `bg_item`: g_client.rs:18, g_active.rs:22/27,
  g_main.rs:232/238, g_mover.rs:28, g_cmds.rs:26, g_target.rs:16, g_items.rs:47).
- Read-only data declared `static mut`: pmove tunables pm_stopspeed ..
  pm_spectatorfriction (bg_pmove.rs:37-61, never written anywhere),
  bg_numItems (bg_misc.rs:778, never written), bg_itemlist and eventnames
  (bg_misc.rs:70, 1167; only read). `pm`/`pml` are per-call scratch state in
  globals (bg_pmove.rs:31-33).
- libc `qsort` with `extern "C"` comparators (g_main.rs:29, g_team.rs:62).
  Must stay qsort-equivalent where the C's unstable order is observable
  (ranks): `sort_unstable_by` is not guaranteed to match glibc's qsort
  (merge sort) for ties; glibc qsort is stable in practice, so `sort_by`
  (stable) would match it (inferred; a differential test decides).

### B.4 Duplication across crates (q_shared / q_math / botlib types)

- q_shared types: `playerState_s`, `entityState_s`, `usercmd_s`, `trace_t`,
  `vmCvar_t` are hand-defined in q3bg/q_shared_h.rs, q3cl/src/types.rs,
  q3renderer/src/types.rs, bindgen'd in qcommon (OUT_DIR sys.rs), and
  generated again in q3ref-game/tests/lockstep/fields.rs and
  q3ref-cgame/tests/lockstep/fields.rs. `sharedEntity_t`/`entityShared_t`:
  q3game/g_public_h.rs and q3sv/src/types.rs.
- Vector macros: q3bg/q_shared_h.rs:671-790, q3cl/src/shared.rs:246+,
  q3botlib/src/shared.rs:147-247, q3renderer/src/shared.rs:185-316, and
  q3shared/src/q_math.rs (`_DotProduct`.. :704-737 plus safe `dot/sub/cross`
  :167-178): five implementations.
- Constants defined twice with different types: MAX_QPATH, MAX_INFO_*,
  BIG_INFO_*, PITCH/YAW/ROLL, ERR_* in q3shared (usize/c_int) and
  q_shared_h (i32); mod.rs:93-101 picks winners by explicit re-export.
- botlib structs (`botlib_export_s`, `bot_goal_s`, `aas_entityinfo_s`,
  `bot_moveresult_s`, `weaponinfo_s`, ...): q3game (botlib_h, be_*_h),
  q3botlib/src/types.rs, q3sv/src/types.rs, q3cl/src/types.rs, qcommon's
  struct_sizes bindgen, and the generated fields.rs.
- Syscall boilerplate (`syscall_fn`, `dllEntry`, `PASSFLOAT`, `syscall!`
  macro) is copied in g_syscalls.rs:27-55, q3cgame cg_syscalls.rs, q3ui
  ui_syscalls.rs.
- Test helpers copied per test file: `elf_symbol` (g_utils_units.rs:122,
  ai_units.rs:467), `DlInfo`/`Mod`/`Pair` in 6 unit-test files.

## C. Removable without losing a degree of freedom

| # | What | Where | Lines | Why nothing is lost |
| --- | --- | --- | --- | --- |
| C.1 | Dead prototypes | g_local_h.rs:435-469 | ~35 | Never defined; would fail to link if called |
| C.2 | Empty header modules + their `pub use` | 8 files listed in B.2, mod.rs:49-91 | ~120 | No items |
| C.3 | Self-`extern "C"` declarations | g_spawn.rs:147-200, g_mover.rs:21, g_svcmds.rs:22, g_combat.rs:150, ai_dmq3.rs:67, g_team.rs:62 (PrintMsg stays until varargs go) | ~60 | Replace with plain Rust paths (`super::SP_func_door`); gains type checking. Keeps exports for tests |
| C.4 | botlib vtable structs | botlib_h.rs:166-939 | ~770 | Game never uses them; point the test host at q3botlib's (or q3sv's) types instead (bots.rs:274-301, host.rs:557). Layout checks for them belong to q3botlib/q3sv |
| C.5 | Never-called traps and helpers | g_syscalls.rs (36 wrappers), q_shared_h.rs (Distance, DistanceSquared, Vector4Copy, VectorNormalizeFast) | ~200 | Module-internal wrappers; the engine still serves those syscall numbers for QVMs. OtherTeamName/TeamColorString: test-only users |
| C.6 | Stale "still C" docs | mod.rs:12-23, 24 header docs, 4 test docs | ~60 | Documentation only |
| C.7 | `static mut` -> `const`/`static` for never-written data | bg_pmove.rs:37-61 (12 tunables), bg_misc.rs:778 (`bg_numItems`), 12 `static mut maxclients` caches -> one module cvar read at init | ~40 touched | Values never written (grep), so behaviour identical. `bg_numItems`, `bg_itemlist` are read by symbol in tests/bg.rs:433-445 and lockstep.rs (sym_addr) -- keep as `#[no_mangle] static` (immutable) and they stay findable; `bg_itemlist` needs a `Sync` wrapper or `&'static CStr` fields since `gitem_t` holds `*mut c_char` |
| C.8 | Per-file index helpers | 8 copies (B.3) | ~40 | One `ent(n)`/`client(n)`/`item(n)` in g_utils |
| C.9 | Duplicate vector macros/constants | q_shared_h.rs:671-790 vs q3shared | ~120 | q_shared_h has no cfg(missionpack) (checked), so it can move into q3shared as the one definition (except `random()`/`crandom()`, which call the module's `rand` at q_shared_h.rs:661 and must stay per module) |

Total removable without touching behaviour: roughly 1,400 lines of 46.8k,
mostly C.4. The big wins are rewrites (D), not deletions.

## D. Rewrites into idiomatic Rust

### D.1 Cheap and mechanical (S-M each)

1. **Safe trap layer** (S-M): keep g_syscalls.rs as the only place that knows
   the int encoding; give each trap a safe signature: `&CStr` in, `&mut [u8]`
   for out-buffers (buffer+len pairs become slices: trap_Argv,
   trap_GetConfigstring, trap_GetUserinfo, trap_Cvar_VariableStringBuffer,
   trap_FS_*), `&Vec3` for vectors, `-> trace_t` instead of out-param,
   `bool` for qboolean, entity numbers instead of `*mut gentity_t`. 1,106
   call sites; mechanical. Keep `extern "C"` shims only for the few the
   tests call.
2. **Vec3 value type** (M): replace the pointer macros (904 call sites) with
   `[f32;3]` (or a `Vec3` newtype) by value/reference and inherent ops.
   Bit-exact if each op keeps its C order (see D.3). Removes most
   `.as_ptr()` noise (~2,700 lines).
3. **Self-calls by Rust path** (S): C.3, and drop `#[no_mangle]` from
   everything the tests do not look up (keep the ~106 symbols the unit tests
   and lockstep use; ELF symtab lookup would still find mangled names by last
   path component in native.rs, but not in the unit tests' `elf_symbol`,
   which matches exact names).
4. **Enums for int codes** (S-M): gametype, team_t, moverState_t,
   clientConnected_t, spectatorState_t, weapon_t, meansOfDeath_t, LTG_* bot
   goals. Must stay `c_int` where they are stored in ABI structs
   (playerState/entityState fields) or sent as text; `#[repr(i32)]` enums
   inside private structs are fine.
5. **Field-name lookups instead of byte offsets** (S): `G_Find` takes a
   closure or an enum `{Classname, Targetname, Team}` instead of `FOFS`;
   the spawn-field table becomes `fn(&mut GEntity, &str)` setters.
6. **Strings** (M): `char *` fields in gentity (classname, model, target,
   targetname, team, message, ...) are G_NewString'd from the 256 KB pool;
   make them `&'static CStr` (pool-backed, reset per level) or interned ids.
   Fixed buffers formatted with `Com_sprintf`/`va` (256 sites) can move to a
   small `ArrayString`-like writer, but printf formatting must stay byte for
   byte (`%f`, `%5.2f`, `%i`): keep libc `snprintf` behind one safe helper
   (`cfmt!`) rather than Rust `format!`.
7. **Read-only tables** (S): C.7; `bg_itemlist` as `static [GItem]` with
   `&'static CStr` fields; `eventnames` as `[&CStr]`.
8. **Bot containers** (M): waypoints `Vec<Waypoint>` per bot (no global pool,
   no intrusive lists), activate stack `ArrayVec<_, 8>`, `botstates:
   [Option<Box<BotState>>; 64]`. Box is a heap value: allocate only outside
   error-reachable paths, or keep the pool (see D.2.3 on Com_Error).

### D.2 Deep (L-XL)

1. **Entity arena with indices** (L-XL). Target shape:
   ```rust
   #[repr(C)] pub struct GEntity { pub s: entityState_t, pub r: entityShared_t, pub g: EntGame }
   pub struct EntGame {            // Rust layout, private
       client: Option<ClientNum>, parent: Option<EntNum>, target_ent: Option<EntNum>,
       chain/enemy/activator/teamchain/teammaster/nextTrain/prevTrain: Option<EntNum>,
       think: Option<Think>, touch: Option<Touch>, use_: Option<Use>, ... // enums, match dispatch
       classname: Option<&'static CStr>, ...
   }
   #[repr(C)] pub struct GClient { pub ps: playerState_t, pub g: ClientGame }
   ```
   The engine sees only the `s`+`r` prefix at `size_of::<GEntity>()` stride
   and `ps` at `size_of::<GClient>()` stride (G_LOCATE_GAME_DATA), so this
   keeps DoF 1-4. Constraints: the arrays must stay at stable addresses
   (statics) because the engine keeps the pointers between calls; the
   engine writes `r` (link state) during trap_LinkEntity etc., so Rust must
   not hold `&`/`&mut` to an entity's shared part across such a trap
   (use `UnsafeCell`/raw access for the shared prefix, safe access for
   `g`); and re-entrancy (A) forbids a single long-lived `&mut Game`.
   Callbacks to enums: 72 functions, 93 assignment sites. Every function
   signature changes from `*mut gentity_t` to `EntNum` (570 lines mention
   the type): this is the bulk.
2. **Globals into a game context** (L): 125 `static mut` in q3game (+18 in
   q3bg, 22 fn-local) into `struct Game { level, cvars, teamgame, bots,
   ... }`. Pass it explicitly or reach it through one accessor. Re-entrant
   traps and Com_Error longjmp mean borrows must be short and never span a
   trap that can re-enter or error; RefCell is ruled out (a leaked borrow
   flag after Com_Error panics in the GAME_SHUTDOWN that follows). Practical
   shape: per-subsystem `UnsafeCell` statics behind narrow accessor
   functions, migrated file by file. The lockstep "fresh load" (restore of
   writable ELF segments, tests/lockstep/native.rs:231-310) requires the
   state to live in .data/.bss: heap-allocated state would break it.
3. **Errors without longjmp** (L, cross-crate): `G_Error`/`Com_Error` ->
   `Result` or a panic caught at `vmMain`. Needs `panic = "unwind"` for the
   module (the workspace profile sets `abort`, and `panic` cannot be
   overridden per package), or a Result-returning rewrite of every
   error-reachable path. Only after this can the module own Vec/Box/RefCell
   freely. With panic=abort, any new bounds-checked indexing turns a C
   out-of-range read into a process abort rather than ERR_DROP: rewrites
   should index with explicit checks that call G_Error, as the port does now.
4. **pmove as a value** (M, high payoff, low risk): `pm`/`pml` globals
   (bg_pmove.rs:31-33) into `struct PmoveCtx<'a> { pm: &'a mut Pmove, pml: Pml }`
   with methods; `pmove_t` callbacks (trace, pointcontents:
   bg_public_h.rs:213-230) into a `&mut dyn PmoveWorld` trait object.
   `pmove_t` is not engine ABI (shared between this module and cgame only).
   2,094 + 384 lines, self-contained, ~28,000 Pmove calls per module
   compared in tests/bg.rs. Keep a thin `extern "C" fn Pmove(*mut pmove_t)`
   shim for the differential test.
5. **Varargs printing** (M): 401 call sites through `variadic!` naked-asm
   functions, then called back via C varargs. Replace with a Rust macro that
   formats with libc `snprintf` once (exact bytes) and calls `trap_Printf`;
   keep `Com_Printf`/`Com_Error` symbols only if q3shared still needs them.

### D.3 pmove bit-exactness: what it forbids and what it does not

Checked: bg_pmove.rs:11-14 documents the policy: "the double literals
(0.001, 0.25, 0.5, 1.5, 3.0, 1.0) and sqrt make the expressions they are in
double, narrowed where the C stores to a float", e.g. bg_pmove.rs:318-319,
782-783, 886, 987; bg_slidemove.rs:54, 130, 155; bg_misc.rs:1090-1155.

Forbidden (changes bits): f64 where the C has float or float where the C
widens to double; `mul_add`/FMA (Rust never contracts, so only explicit
calls); reassociation (`a+b+c` order, fold order, SIMD horizontal sums);
replacing `(x as f64).sin() as f32` by `f32::sin`; replacing `c_ftoi` with
`as i32` (saturating vs INT_MIN); `-ffast-math`-style approximations; changing
the order of trace calls (the callback sequence is compared).

Allowed (bit-identical): Vec3 newtypes and operator overloading that keep
per-component order (`v + b*s` == VectorMA); references/slices instead of
pointers; operand swaps of a single `+`/`*` (IEEE commutative); enums,
struct reorganisation, methods instead of globals; `f32::sqrt` vs
`(x as f64).sqrt() as f32` (correctly rounded both ways: identical, inferred
from IEEE double-rounding bounds). Caution: `Iterator::sum` on floats
starts from -0.0 in current Rust but from +0.0 in older versions; write
the three-term sums out.

**Finding (conflict between DoF 4 and DoF 6):** the port is bit-exact to
id's *gcc-compiled native C*, not to the QVM. tests/lockstep.rs:121-129
records that the shipped QVM "parts from the C early in every case ... by 1
ulp in a pmove trace (q3dm6) ... the VM's float code (lcc, interpreted)
does not round as gcc's does". q3lcc compiles `double` as 32-bit float, so
the QVM evaluates these expressions in float (inferred: the double
intermediates are the likely cause). So today native Rust qagame/cgame and
the QVMs do *not* agree bit for bit in pmove, exactly as id's 1.32 native
DLLs and QVMs did not. If DoF 4 is a hard requirement, pmove must move to
float-only (QVM) semantics: that *simplifies* the code (drop every `as f64`
widening) but breaks the gcc-C oracle comparison for pmove (tests/bg.rs
pmove_*, lockstep) unless the oracle is built float-only too (e.g. a
ub-patch removing the double literals, or comparing against the QVM via the
existing LOCKSTEP_QVM=1 participant). This is a decision to make, not a free
simplification.

## E. unsafe: measurement and plan

Counts (grep, lines):

| | q3game (41.3k) | q3bg (5.5k) | q3ref-game tests |
| --- | ---: | ---: | ---: |
| lines containing `unsafe` | 1,164 | 82 | 845 |
| `static mut` defs | 125 (22 fn-local) | 18 | 40 |
| `unsafe extern "C" fn` defs | 887 | 20 | - |
| `unsafe fn` defs (Rust ABI) | 64 | 58 | 166 |
| safe fn defs | 56 | 8 | - |
| `unsafe {` blocks | 38 | 1 | 190 |
| `#[no_mangle]` | 935 (88 on statics) | 38 | 1 |
| lines with `*mut`/`*const` | 1,958 | 71 | 970 |
| lines dereferencing `(*x)` | 5,714 | 645 | - |
| `addr_of_mut!` | 258 | 9 | 5 |
| `.offset/.add/.sub` | 282 | 44 | 165 |
| C string literal lines | 1,212 | 447 | 46 |
| transmute / from_raw_parts | 0 / 0 | 0 / 0 | 17 / 29 |

Because nearly every function is `unsafe fn` (94% in q3game), "lines with
unsafe" understates it: in practice the whole module body is unsafe
context. Classified by cause (functions, approximate):

1. Irreducible FFI: dllEntry, vmMain, 183 traps, 7 variadic entry points
   (~190 fns, g_syscalls.rs + g_main.rs:252-400). Confine to one module.
2. Global mutable state: 143 statics (+22 fn-local), touched by most
   functions (652 lines use `level.`, 219 cvar reads, 94 `g_entities`).
3. Raw pointers between structs: the gentity/gclient/level/bot graph
   (B.3); the dominant cause of unsafe signatures.
4. Pointer arithmetic: 326 lines (entity/item indexing, G_Alloc pool,
   FOFS, string buffers).
5. C strings: char* fields, 1,659 literal lines, 368 libc string calls.
6. Unions/transmute: none in the module (PASSFLOAT uses `to_bits`).
7. Other: naked-asm variadics (q3shared), longjmp across frames, qsort
   callbacks, fn-pointer callbacks.

Order and what is left (estimates of unsafe-context functions, inferred):

| Step | Cost | Unsafe fns left |
| --- | --- | --- |
| 0. Today | - | ~94% (1,029/1,093) |
| 1. Safe trap layer + Vec3 values + read-only statics immutable (D.1.1, D.1.2, C.7) | M | ~90%: functions still touch `static mut`; but `unsafe` operations per function drop sharply (no pointer params for vectors/buffers) |
| 2. pmove/bg as values (D.2.4) | M | q3bg ~10% (only the shim); q3game unchanged |
| 3. Entity arena + callback enums + index fields (D.2.1) | L-XL | ~60%: entity access goes through one accessor module; remaining unsafe is the globals |
| 4. Globals into contexts with scoped accessors (D.2.2) | L | ~10-15%: g_syscalls, vmMain, the arena/context accessors, G_Alloc pool, printf helper |
| 5. Errors as Result/unwind (D.2.3) | L, cross-crate | ~5%: FFI only; Vec/Box/RefCell become usable |

## F. Test coupling (q3ref-game)

Behavioural (survive refactors as long as the module ABI is kept):
- lockstep syscall-stream comparison (tests/lockstep.rs + host.rs, botlib.rs,
  bots.rs, paths.rs): every syscall normalised (entity pointers to numbers,
  strings by content, floats by bits), host answers, vmMain returns. This is
  the strongest test and depends only on dllEntry/vmMain and the syscall ABI.
- The QVM participant (LOCKSTEP_QVM=1, lockstep.rs:905-940, qvm.rs) already
  compares only syscalls + `sharedEntity_t` + `playerState_t`: proof that a
  behaviour-level state comparison exists and works.

Internal (would block the refactors in D):
- lockstep state walk (lockstep.rs:845-910, walk.rs, fields.rs 5,157 lines
  generated by genfields.py from q3game's header modules): every field of
  `level_locals_t`, `gclient_t`, `gentity_t`, `bot_state_t` (`botstates`)
  compared, globals found by name (`level`, `botstates`, `bg_itemlist`,
  `bg_numItems`), function pointers compared by symbol name. Any struct
  change, renaming, enum-for-callback or index-for-pointer breaks it. Also
  `Native::fresh` (native.rs:231-310) assumes all state is in writable ELF
  segments.
- Layout tests (layout_baseq3.rs, layout_missionpack.rs, layout_*.in 1,943
  lines, src/layout.c 1,974 lines): 57 structs pinned to C offsets; about 13
  of them are module-private (gentity_s beyond the prefix, gclient_s,
  level_locals_t, playerTeamState_t, clientSession_t, clientPersistant_t,
  bot_state_s, bot_waypoint_s, bot_activategoal_s, bot_settings_s, pml_t,
  pmove_t, gitem_s) and 5 are engine<->botlib vtables the game does not use.
- Unit differential tests (ai_units, ai_dmq3_units(+.in), ai_team_units(+.in),
  g_utils_units, g_misc_units, g_mover_units, g_weapon_units(+.in),
  g_client_units: ~10.6k lines) call 106 distinct functions/globals by C
  name through dlsym/ELF symtab with C signatures, and compare g_entities,
  level and whole `bot_state_t` bytes. They pin names, `extern "C"`
  signatures, and layouts. Written while the module was half C; most of
  what they reach is now also exercised by lockstep (bot coverage 72.9% /
  73.5% per PORT-REPORT), but they still hit directed cases lockstep does not.
- tests/bg.rs (1,682 lines): Pmove/BG_* by symbol and `pmove_t` layout
  (behavioural at the function level), plus the `pml` and `c_pmove`
  globals and the `bg_itemlist`/`eventnames` tables by symbol (internal).

How to move them to the behavioural level:
1. lockstep: make the state comparison a projection: the Rust side
   implements a test-only `fn c_view(&self) -> Vec<(path, V)>` per struct
   (or the walker gets a mapping table), so the C structs and refactored Rust
   structs are compared field-by-meaning, not by layout. Or drop to the QVM
   level (shared entity + playerState + syscalls), accepting later detection
   (the planted-bug notes show two catches that came from private state:
   g_entities[179].nextthink, and one from ps, which stays).
2. Unit tests: keep `extern "C"` shims for the functions they call during a
   transition, then retire each unit-test file when its source file is
   refactored and lockstep coverage of that file is confirmed (gcov
   LOCKSTEP_C_DIR exists for that).
3. Layout tests: restrict to ABI structs (list in A); delete the 13 private
   ones and move botlib vtables to q3botlib/q3sv.
4. bg.rs: compare only playerState/pmove outputs and the trace/callback
   sequence; drop `pml`/`c_pmove` (pml is cleared at the start of each
   PmoveSingle).

## G. Top recommendations (payoff/effort)

1. **Delete scaffolding (C.1-C.6, C.8)** -- S, risk very low. ~1,300 lines,
   self-`extern "C"` declarations become checked Rust paths. C.4 needs the
   test host to use q3botlib's types.
2. **Safe trap layer** (D.1.1) -- S-M, low risk (lockstep compares every
   syscall). Slices instead of pointer+len, `-> trace_t`, `&CStr`. Unlocks
   safe call sites everywhere.
3. **pmove/bg_slidemove as a context struct with a world trait** (D.2.4) --
   M, low risk, high value because pmove is shared with cgame and is the
   bit-exactness core; tests/bg.rs keeps comparing through a shim.
   Decide first the DoF 4 vs gcc-oracle question (D.3).
4. **Vec3 by value + immutable read-only tables** (D.1.2, C.7, D.1.7) -- M,
   low risk if op order is kept; removes ~2,700 pointer-noise lines.
5. **Make the lockstep state comparison layout-independent** (F.1) and trim
   layout tests to ABI structs (F.3) -- M, no product risk; prerequisite for 6-7.
6. **Entity arena: `GEntity { s, r, g: EntGame }` with `EntNum` links and
   callback enums** (D.2.1) -- L-XL, medium risk (re-entrancy and the engine
   writing `r` during traps are the traps for the unwary).
7. **Globals into per-subsystem contexts** (D.2.2), bot containers (D.1.8)
   -- L, medium risk; retire unit tests file by file as each moves.
8. **Errors without longjmp** (D.2.3) -- L and cross-crate (needs engine
   cooperation and panic=unwind); do last, and only if the Rust-interface
   option in H is chosen.

## H. Open question: native modules through id's C ABI vs a Rust interface

Keep the C ABI: native third-party qagame .so files built against the same
`dllEntry`/`vmMain(int, 12 ints)` ABI (ioquake3-style x86_64 mods use the same
signatures, inferred) keep loading; the lockstep tests keep working as they
are (they dlopen the Rust module beside the C one and need it to be a .so
with that ABI and state in static data).

Rust interface (engine calls a `GameExports` trait, module calls a
`GameImports` trait; module linked into the engine or loaded as a same-
compiler Rust dylib): deletes on the module side g_syscalls.rs (976 lines),
PASSFLOAT/float-bit encoding, `dllEntry`, the 12-int `vmMain` switch, the
variadic `syscall` call path, and lets errors be `Result`s and buffers be
slices; on the engine side it deletes Sys_LoadDll/VM_DllSyscall for game
modules. It does not delete the engine's int-encoded syscall dispatcher
(SV_GameSystemCalls) because QVMs still need it, so the engine gains a
second (trait) path that must stay equivalent to the QVM path. It also
changes the test strategy: the Rust module would no longer be a .so beside
the C oracle; the harness would need an adapter that drives the trait from
the same scripted engine (feasible, and "fresh load" becomes "construct a
new Game"). Lost: loading third-party native .so mods (QVM mods unaffected).
