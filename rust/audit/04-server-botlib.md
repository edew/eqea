# Audit 4: q3sv (server) and q3botlib (botlib)

Scope: `rust/q3sv` (9,174 lines: 6,838 hand-ported + 2,312 generated `types.rs` + 24 `engine.rs`) and
`rust/q3botlib` (30,679 lines: 25,773 ported + 4,906 generated `types.rs`), with their tests
(`q3sv/tests` 3,792 lines, `q3botlib/tests` 2,325 lines) and their oracles where the tests touch them.
Everything below was checked by reading and grep unless marked *(inferred)*. No builds or tests were run.

## Headline numbers (shipped `src/`, measured with grep)

| | q3sv | q3botlib |
|---|---|---|
| functions (excl. types.rs) / `unsafe fn` | 172 / 157 (91%) | 841 / 769 (91%) |
| `#[no_mangle]` items | 147 | 773 |
| ...of which another non-oracle crate links by name | 8 (`SV_Frame`, `SV_Init`, `SV_Shutdown`, `SV_PacketEvent`, `SV_ShutdownGameProgs`, `SV_GameCommand`, `BotDrawDebugPolygons`, `botlib_export`) | 1 (`GetBotLibAPI`) |
| `extern "C" fn` (defs + bindgen fn-pointer types) | 307 (156 in types.rs) | 848 (157 in types.rs) |
| `static mut` items / references to them | 44 / 627 | 109 / 1,450 (`aasworld` alone 572) |
| raw-pointer derefs `(*x` | 594 | 3,789 |
| pointer arithmetic `.add/.offset/.sub/offset_from` | 119 | 680 |
| `*mut` / `*const` | 371 / 73 | 1,349 / 74 |
| C-string calls (strcpy/strlen/Q_str*/Com_sprintf/Info_*) | 119 | 272 (+306 `cs!` literals, 254 `bprint!` printf calls) |
| `transmute` | 1 macro (`fp!`, used for 22 slots) | 0 |
| `variadic!` naked-asm trampolines | 2 | 7 |
| `asm!` | 0 | 8 (`ldouble.rs`, x87) |
| lines containing `unsafe` (PORT-REPORT metric) | 355 | 1,014 |

The "lines containing unsafe" figure badly understates it: 91% of functions are `unsafe fn`, so
essentially every statement in both crates is in an unsafe context.

The most important structural fact: **q3botlib depends only on q3shared** (Cargo.toml), and talks to
the engine only through `botimport` (a fn-pointer table) and to callers only through
`botlib_export_t`. It can be made safe on its own. **q3sv depends on qcommon's raw-pointer, `extern
"C"`, longjmp-on-error API** (`Com_Error` unwinds through `qcommon::abortframe`, PORTING.md "Errors"),
so its unsafe floor is set by qcommon, not by itself.

---

# q3sv

## A. Necessary complexity (brief)

- Protocol 68: snapshot delta encoding order (`sv_snapshot.rs:63-115`, `SV_EmitPacketEntities`: new/old
  merge by entity number, baseline for new entities, `MAX_GENTITIES-1` terminator), the netchan xor
  encode/decode keyed on challenge, sequence and the last command strings (`sv_net_chan.rs`), fragment
  queueing (#462), gamestate, download windows, pure checks, OOB commands, master heartbeats, the
  authorize server (1.32c clients still use it), rate control.
- The QVM syscall ABI (`sv_game.rs:274-916`, ~180 `G_*`/`BOTLIB_*`/`TRAP_*` numbers with their odd
  returns, e.g. `BOTLIB_EA_ACTION` returning -1): must stay for QVM mods (DoF 3), and it serves native
  modules too.
- Game memory: `sharedEntity_t`/`playerState_t` live in the module's memory with a module-chosen
  stride (`SV_GentityNum`, `sv_game.rs:76-84`); their layout is the game ABI.
- Visibility (PVS, areas, portals, the `lastCluster` quirk) and the world-sector tree. The order of the
  entity chains in a sector decides the order `SV_AreaEntities` returns, which the game's trigger and
  touch logic sees *(inferred: order-sensitive, so any replacement must keep chain order)*.

## B. Unnecessary complexity

1. **Link-time inversion qcommon -> q3sv.** q3sv depends on qcommon, but qcommon and q3cl call the
   server through `extern "C"` declarations resolved at link time (`qcommon/src/common.rs:145-149`,
   `qcommon/src/cmd.rs:40`, `q3cl/src/shared.rs:224-225`). The declarations are not checked against the
   definitions: `qcommon/src/cmd.rs:40` declares `SV_GameCommand() -> u32`, q3sv defines `-> c_int`
   (`sv_game.rs:990`); `qcommon/src/common.rs:145` takes `*const c_char`, q3sv's `SV_Shutdown` takes
   `*mut c_char` (`sv_init.rs:597`). Harmless on x86-64, but this is how a real mismatch would slip in.
   The same happens the other way: `q3sv/src/engine.rs:9-24` declares `CL_MapLoading`,
   `CL_ShutdownAll`, `CL_Disconnect`, `Sys_*` and `GetBotLibAPI` as link-time externs, resolved by q3cl or
   q3null, and in the tests by `q3ref-server/src/support.c`.
2. **139 of the 147 `#[no_mangle]` items are only called from Rust** by path (made `pub` for the tests,
   lib.rs:6-7). The `lib.rs` doc still says the C "links against it unchanged" (`lib.rs:1-5`), but no C
   remains.
3. **About 1,280 lines of duplicated botlib types.** `types.rs:1027-2307` is bindgen of `botlib.h`
   (aas_*, bot_*, `botlib_import_s`/`botlib_export_s` and friends). `q3botlib/src/types.rs` has the same
   structs, and so does `q3cl/src/types.rs` (a third copy of `botlib_export_t`). The copies are
   different Rust types, so `GetBotLibAPI` is declared returning `*mut c_void` (`engine.rs:23`) and cast
   (`sv_bot.rs:567`). The import table is filled through `fp!`, a `transmute` of every function pointer
   (`sv_bot.rs:515-560`), because the bindgen prototypes spell their parameters differently.
4. **Hand-rolled containers.**
   - The netchan send queue is an intrusive list with a self-pointer: `client_t.netchan_end_queue` is
     `*mut *mut netchan_buffer_t` and points into the same `client_t` (`sv_client.rs:480`,
     `sv_net_chan.rs:122-164`). That self-pointer is the source of the use-after-free the port found in
     id's code, and `sv_init.rs:262-268` still has to repair it after `SV_ChangeMaxClients` copies the
     clients.
   - `svs.clients` is a `Z_Malloc`'d array of about 84 KB `client_t`s (`sv_init.rs:215, 241-256`), copied
     by hand through hunk temp memory.
   - The snapshot entity ring is a raw pointer plus modulo (`sv_snapshot.rs:76, 82, 452`).
   - The world sectors are a static array whose `children` and `entities` fields are raw pointers, and
     each `svEntity_t` carries a `nextEntityInWorldSector` link (`sv_world.rs:55-76`).
   - 27 `*mut cvar_t` statics are dereferenced 119 times (`sv_main.rs:53-102`).
5. **Fixed static scratch buffers** standing in for locals or Strings: `systemInfo[16384]`
   (`sv_init.rs:305`), `expand_string[1024]` (`sv_main.rs:112`), `sv_outputbuf` (`sv_main.rs:461`),
   `gamestate_msgBuffer` (`sv_client.rs:589`), `nClientChkSum/nServerChkSum[1024]`
   (`sv_client.rs:1031-1032`). The msg buffers are protocol-sized and fine. The others aren't part of any
   format.
6. **Variadic definitions only Rust calls.** `SV_SendServerCommand` (`sv_main.rs:224`) and
   `BotImport_Print` (`sv_bot.rs:198`) are defined through `q3shared::variadic!`, a naked x86-64 System V
   trampoline. Their only callers are Rust code in this crate and the botlib's `bprint!`. That
   trampoline is a cross-platform blocker (DoF 5) that buys nothing here.
7. **Dead code (small):** `SV_GameError`, `SV_GamePrint` and `SV_NumForGentity` (`sv_game.rs:58-75`)
   have no non-test callers.
8. **gen-types** (`q3sv/gen-types`, 41-line bindgen driver, its own Cargo.lock): it exists to regenerate
   `types.rs`, which PORTING.md says should become hand-owned. The 353 layout-assertion lines in
   `types.rs` pin `server_t`, `client_t`, `serverStatic_t`, `svEntity_t` and `clientSnapshot_t`, which no
   C, QVM, wire or file format shares. Only `sharedEntity_t`/`entityShared_t` (and qcommon's
   entityState/playerState/usercmd) are ABI.

## C. Removable without losing a degree of freedom

| Candidate | Where | Size | Why nothing is lost |
|---|---|---|---|
| Duplicated botlib types + `fp!` transmute | `types.rs:1027-2307`, `sv_bot.rs:509-560` | ~1,300 lines | q3sv and q3botlib are always linked into the same binary (`q3server/Cargo.toml:26-27`, `q3client/Cargo.toml:32-34`). Depend on q3botlib and use its types, or better, its Rust API (G4). |
| `#[no_mangle]` on 139 items | all `sv_*.rs` | 139 attrs | Not referenced by name outside q3sv (checked by grep over non-oracle crates). The oracle renames its C to `ref_*`, so nothing there collides or depends on them. |
| Link-time `extern "C"` to qcommon/q3cl | `engine.rs`, `qcommon/src/common.rs:145-149`, `cmd.rs:40`, `q3cl/src/shared.rs:224` | ~30 lines | Replace with a `ServerHooks` table (Rust fn pointers) registered by q3server/q3client at startup. The q3sv tests' fakes (`support.c`'s `GetBotLibAPI`, `CL_*`, `Sys_*`) then become Rust impls. |
| Dead fns | `sv_game.rs:58-75` | ~18 lines | No callers outside tests |
| `variadic!` trampolines | `sv_main.rs:224`, `sv_bot.rs:198` | ~40 lines | Format in Rust by calling libc `snprintf` (calling C variadics is stable and portable), then pass the buffer. printf output stays byte-for-byte the same. |
| gen-types crate | `q3sv/gen-types/` | ~120 lines + lock | Once `types.rs` is owned source (PORTING's stated long-term form) |

## D. Idiomatic rewrites

Cheap and mechanical (S):
- Remove `#[no_mangle]` and `extern "C"` from internal functions. Keep `extern "C"` only on
  `SV_GameSystemCalls` (it is passed to `VM_Create`) and on the import-table callbacks until G4.
- Replace `variadic!` with a `cformat!` macro that `snprintf`s into a buffer.
- `SV_GentityNum`/`SV_GameClientNum`/`SV_SvEntityForGentity` become one `GameEntities { base, stride,
  count }` accessor that checks `num < sv.num_entities` and returns `&mut sharedEntity_t`. Today the
  arithmetic is `wrapping_offset` with no check (`sv_game.rs:76-84`).
- `client_t` arguments: most functions take `*mut client_t` and immediately do `&mut *client`. Pass
  `&mut client_t` or a client index.

Medium:
- `svs.clients` becomes a `Vec<client_t>` (or `Box<[client_t]>`), and `SV_ChangeMaxClients` becomes
  `resize`/`truncate`.
- The netchan queue becomes `VecDeque<Box<netchan_buffer_t>>` (or `VecDeque<Vec<u8>>`). This deletes
  `netchan_start_queue`, `netchan_end_queue`, the self-pointer and the repair at `sv_init.rs:262-268`.
- The snapshot entities become a `Vec<entityState_t>` ring indexed by `% len`.
- The world sectors become `[Sector; 64]` with `u16` child indices. The entity chains become `u16` links
  in `svEntity_t`, kept head-inserted so the chain order and the `SV_AreaEntities` order stay the same.
- Cvars become typed handles (`CvarRef` with `.integer()`/`.value()`). This depends on qcommon exposing
  them.
- C strings: `userinfo`, `reliableCommands[64][1024]` and `lastClientCommandString` are protocol-bounded.
  Keep fixed `[u8; N]`, but access them through `CStr`/`&[u8]` helpers instead of
  `Q_strncpyz`/`strlen` (33 + 19 sites).

Deep (L/XL):
- Server state as one `Server { svs, sv, gvm }` passed by `&mut`, not three `static mut`s. Blocked by
  `Com_Error`'s longjmp (PORTING.md "Errors": no owned heap values or guards across a call that can
  reach `Com_Error`; q3sv makes 27 direct `Com_Error` calls, and most qcommon calls can reach it). Until
  qcommon's error model becomes `Result` or unwind + `catch_unwind` (`panic = "abort"` today,
  `Cargo.toml` profiles), Vecs and Boxes may live only in globals, never on the stack across engine
  calls. That is enough for the medium items above, because they live in `svs`/`sv`.
- The syscall dispatcher with a validated VM memory view (see G6).

## E. unsafe in q3sv, by cause

Rough split of the unsafe operations (derefs, arithmetic, global accesses, FFI calls) *(estimates from
the counts above)*:

| Class | Share | What | Removal |
|---|---|---|---|
| (1) Irreducible FFI | ~20% | QVM/native module memory: about 200 `vma()` sites in the dispatcher, plus `sv.gentities`/`gameClients` stride access; libc (30 calls) | Confine to one `VmMem` view (bounds-checked slices) and one `GameEntities` accessor. Remains as about 2 small unsafe modules. |
| (2) Global mutable state | ~30% | `svs`, `sv`, `gvm`, 27 cvar pointers, scratch buffers (627 refs) | One `static SERVER` accessed through a single `with_server` function. True removal needs the qcommon error model. |
| (3) Pointers between engine structs | ~20% | `client_t*` everywhere, `gentity` pointers into game memory, sector/entity links, netchan queue self-pointer | Indices plus the accessors (D, medium) |
| (4) Pointer arithmetic | ~10% | `svs.clients.offset` (29), snapshot ring, msg data | Vec/slices |
| (5) C strings | ~15% | 168 `c_char`, 560 `c!` literals, Info strings, commands | `CStr`/`&[u8]` helpers. Formatting must stay printf-identical (console logs are compared). |
| (6) transmute/unions | <1% | `fp!` | Disappears with the Rust botlib boundary |
| (7) qcommon's API itself | (overlaps all) | Every qcommon function is `unsafe extern "C"` with raw pointers (MSG_*, CM_*, Cvar_*, FS_*) | Only fixable in qcommon. Wrapping it locally would just add a layer. |

Order and what is left *(inferred)*: dead code + `no_mangle` + variadic (little unsafe removed, but
it unlocks the rest) -> Rust botlib boundary (-3%) -> containers and accessors (-30%) -> `VmMem` view
(-15%). About 50% stays until qcommon's API and error model change. After that, about 10% (VM memory,
game memory, libc).

## F. Test coupling (q3sv)

- `tests/compare_server.rs` `layout` (line 51) checks 182 sizes and offsets against the C, including
  `client_t`, `server_t`, `serverStatic_t` and `svEntity_t`. Only the ABI structs need that.
- `tests/common/mod.rs:842-1079`: `dump_sv`, `dump_svs`, `dump_client`, `dump_client_frames`,
  `dump_sectors` and `dump_sventity` hex-dump whole structs, with pointers mapped to indices. They are
  compared after every scenario step (`scenario_generated`, `scenario_regressions`, `scenario_shipped`).
  They also read q3sv's globals by path (`q3sv::sv_main::{svs, sv, gvm}`,
  `q3sv::sv_world::{sv_worldSectors, sv_numworldSectors}`, `mod.rs:797-844`) and hard-code
  `worldSector_t` field offsets (`mod.rs:852-856`). **Every refactor in D breaks these.** The same
  scenarios already compare packets, prints and the fake game/botlib logs (`compare_server.rs:1-15`), so
  the move to the behavioural level is: drop the state dumps, keep packets, prints and the syscall/VM_Call
  logs, and add `SV_AreaEntities`/`SV_Trace` query results to the world tests. You lose a little
  sensitivity to state that has not yet shown up in output. Gaining it back costs a few extra steps per
  scenario.
- `q3ref-server/src/support.c` provides the port's `GetBotLibAPI`, `Sys_*` and `CL_*` by C name (it
  links into the port), and a fake native game through `Sys_LoadDll`/`vmMain`. If B1 becomes a Rust hook
  table, these fakes must become Rust impls (or a C-ABI adapter kept in the test crate). If the native
  module C ABI were dropped (open question), the scenario harness would also lose its fake-game path.
- `tests/compare_server.rs` calls the port's former-static functions by path (e.g. `sv_ccmds::*`,
  `mod.rs:506-518`). Renames and privatisation need matching test edits. The paired `ref_w_*` wrappers
  are the C side.

---

# q3botlib

## A. Necessary complexity (brief)

- The `.aas` format (versions 4/5, the `AAS_DData` header scramble, 14 lumps, `be_aas_file.rs:118-205`)
  from id's paks and third-party maps. Its on-disk structs (`aas_header_t`, `aas_bbox_t` ...
  `aas_cluster_t`, about 13 types) are format.
- The routing, movement-prediction, goal, weapon, chat and character algorithms: bots' behaviour, checked
  by `compare_api` and the qagame lockstep.
- Structs that cross the QVM syscall boundary: `bot_goal_t`, `bot_moveresult_t`, `bot_initmove_t`,
  `bot_input_t`, `bot_match_t`, `weaponinfo_t`, `aas_entityinfo_t`, `aas_areainfo_t`,
  `aas_clientmove_t`, `aas_altroutegoal_t`, `aas_predictroute_t`, `bot_entitystate_t`, `pc_token_t`,
  `bsp_trace_t` (about 15). The other ~70 structs in `types.rs` (`aas_t`, `source_t`, `script_t`,
  `token_t`, `define_t`, `libvar_t`, the chat, goal and move states, routing caches ...) are internal.
- The precompiler's semantics (`#include`, `#define` with params, `#if`, `$evalint`, error text): the
  missionpack and q3 UI menus (via `PC_*` from cgame/ui, `q3cl/src/cl_ui.rs:1050-1055`) and every
  botfile depend on them. No std equivalent exists, and `COM_Parse` (qcommon) tokenizes differently, so
  the two can't be merged.
- Number parsing in x87 extended precision (`ldouble.rs`, `l_script.rs:474-496`), for bit parity with
  id's gcc build. Needed only for the bit parity that the oracle tests check (DoF 6). See D.
- The `bot_forcereachability` / `bot_forceclustering` / `bot_forcewrite` cvars (`q3sv/src/sv_bot.rs:487-489`)
  keep the in-engine AAS compiler alive: `be_aas_reach.rs` (4,145 lines, of which about 300 are
  runtime queries), `be_aas_cluster.rs` `AAS_InitClustering` and `be_aas_optimize.rs`. It also runs
  for a `.aas` without reachabilities (`be_aas_reach.rs:4129`). That is DoF 2 (cvars), so **removing it is
  a trade-off, not a simplification**: about 4,500 lines, in exchange for those three developer cvars
  and recompiling incomplete `.aas` files. Decide explicitly. `compare_api`'s `recompute` test covers it.

## B. Unnecessary complexity

1. **The engine-botlib boundary is C ABI for no reason left.** Both sides are Rust in the same binary.
   `GetBotLibAPI` (`be_interface.rs:369-394`) fills 150 `Option<unsafe extern "C" fn>` slots, and the
   engine calls through `.unwrap()` (`q3sv/src/sv_game.rs:278` `be()`, 138 call sites;
   `q3cl/src/cl_ui.rs:1050-1055`, `cl_cgame.rs:826-831`). `botimport` (`be_interface.rs:41`) is the
   reverse table, including a C-variadic `Print` that drags in `variadic!` and `bprint!`
   (`shared.rs:58-62`, 254 uses). The tables still earn one thing: they are the test seam (q3ref-botlib's
   `import.c` fakes the world and logs every call, and `compare_api` drives both libraries through
   them). A Rust trait keeps that seam. See G4 and the open question.
2. **773 `#[no_mangle]`**, of which only `GetBotLibAPI` is linked by name. Two of them collide with
   q3game's: `bot_developer` (`be_interface.rs:43`, a `c_int`; `q3game/src/game/ai_main.rs:63`, a
   `vmCvar_t`) and `g_gametype` (`be_ai_goal.rs:140`; q3game uses its own). Today that's harmless only
   because q3game is a separately loaded cdylib and the executable exports no dynamic symbols (checked:
   no `-rdynamic` in `.cargo/config.toml` or the build). **Linking a native Rust game into the engine (one
   answer to the open question) would fail to link until these go.**
3. **l_memory** (`l_memory.rs`, 78 lines): a 16-byte header with a MEM_ID/HUNK_ID tag over the engine's
   zone and hunk. There are 198 call sites of `GetMemory`/`GetClearedMemory`/`GetHunkMemory`/`FreeMemory`.
   `FreeMemory` on hunk memory is a silent no-op (`l_memory.rs:62-67`). Rust equivalent: `Box`/`Vec`
   owned by the structures. Observable effects: the engine's zone and hunk accounting, and
   `AvailableMemory()`, which drives routing-cache eviction (`be_aas_route.rs:1363`). Eviction affects
   memory and time, not routes *(inferred: the caches memoise deterministic floods)*. Nothing bots
   depend on.
4. **l_libvar** (`l_libvar.rs`, 176 lines): a linked list of malloc'd name/value pairs with a
   case-insensitive linear search. Callers also cache `*mut libvar_t` across frames
   (`be_ai_move.rs:79-97`, `be_aas_main.rs:40`, `be_ai_goal.rs:143`). Rust equivalent: a
   `Vec<LibVar>`, or a `HashMap` keyed on the lower-cased name, with index handles. The value parser
   `LibVarStringValue` (`l_libvar.rs:22-48`) has its own float arithmetic (f32 accumulate, f64 multiply)
   and must stay exactly as it is. `LibVarChanged` and `LibVarSetNotModified` are dead.
5. **l_struct** (`l_struct.rs`, 399 lines) is reflection by byte offset: `fielddef_t {name, offset,
   type, maxarray, floatmin, floatmax}` tables built with `offset_of!` (`be_ai_weap.rs:41-126`,
   `be_ai_goal.rs:79-117`), written through `*(p as *mut f32)`. There are only three structs
   (`weaponinfo`, `projectileinfo`, `iteminfo`). Rust shape: a `Field<T> { name, kind: Int{bounds} |
   Float{bounds} | Str | Array.., set: fn(&mut T, Value) }` table. That keeps the same parse order,
   bounds and error texts with no raw offsets. `WriteStructure` is dead (tests only).
6. **The precompiler and script** (`l_precomp.rs` 2,372 + `l_script.rs` 1,136 lines) use hand-rolled
   lists and a hash of `define_t` (`l_precomp.rs:341-380`), `GetMemory`'d tokens, fixed 1,024-byte
   `token_t.string`, and `strcpy`/`strcat` with hand-written bounds (`strcat_bounded`, `l_precomp.rs:100`).
   Rust shape: `Vec<Token>`, a `HashMap<Vec<u8>, Define>` (same lookup semantics, case-sensitive) and
   `Vec<u8>` strings, so signed-char comparisons stay explicit. `MAX_TOKEN` stays a limit where the C's
   1024 is observable (error text and truncation).
7. **Debug-only and dead code (verified: no callers outside the crate's tests and the oracle):**
   - 69 functions, about 830 lines. For example `BotDumpMatchTemplates`, `BotDumpRandomStringList`,
     `BotDumpInitialChat`, `BotPrintReplyChatKeys` (`be_ai_chat.rs:2330`), `AAS_RandomGoalArea`
     (`be_aas_route.rs:1689`, 54 lines), `PS_ReadLiteral`, `PS_CheckTokenType/String`, `ReadSigned*`,
     `ResetScript`, `ScriptSkipTo`, `PC_AddDefine`, `PC_SetIncludePath`, `PC_SetPunctuations`,
     `PC_PrintDefineHashTable`, `PC_CheckTokenType`, `PC_SkipUntilString`, `WriteStructure`,
     `AAS_TestMovementPrediction`, `AAS_TraceEndFace`, `AAS_AreaGroundFace`, `AAS_BoxEntities`,
     `AAS_NearbySolidOrGap`, `EA_Tell`, `EA_UseItem/UseInv/DropItem/DropInv`, `ValidClientNumber`,
     `CRC_ProcessByte`, `Log_Flush`, `LibVarChanged`, `LibVarSetNotModified`.
   - In `be_aas_debug.rs:135-663` (about 500 lines), the `AAS_Show*`/`AAS_Draw*`/`AAS_FloodAreas*` tree
     is reachable only from `BotExportTest`, which returns 0 (DEBUG off, `be_interface.rs:206-208`). Only
     `AAS_DebugLine`, `AAS_PermanentLine` and `AAS_ClearShownDebugLines` are live (`be_aas_move.rs:628,
     703, 935`; `be_aas_reach.rs:2874`).
   - `Log_WriteTimeStamped` and its variadic trampoline (`l_log.rs:78-97`).
   - **Total: about 1,350 lines.**
8. **The route-cache read path never loads anything.** `AAS_ReadRouteCache`/`AAS_ReadCache`
   (`be_aas_route.rs:796-900`, about 105 lines) are documented at `be_aas_route.rs:13-19` to reject every
   cache the botlib writes. They are still called on every map load (`be_aas_route.rs:1000`). Only the
   prints are observable (a `.rcd` file is never present in id's data *(inferred)*).
9. **Duplication:**
   - `random()`/`crandom()` copied 7 times (`be_ai_gen.rs:20`, `be_ai_chat.rs:121`, `be_ai_weight.rs:32,
     38`, `be_ai_move.rs:107, 113`, `be_aas_route.rs:119`).
   - The vector helpers on raw `*const f32` (`shared.rs:146-251`) are a fourth copy, besides
     `q3cl/src/shared.rs`, `q3renderer/src/shared.rs` and `q3bg/q_shared_h.rs`. A `q3shared::vec3` on
     `[f32; 3]`, with `_d` variants where the C computes in double, would serve all four.
   - Three copies of the botlib interface structs (q3botlib, q3sv, q3cl `types.rs`).
10. **Variadic trampolines with only Rust callers:** `AAS_Error`, `ScriptError`, `ScriptWarning`,
    `SourceError`, `SourceWarning`, `Log_Write` and `Log_WriteTimeStamped` (`be_aas_main.rs:47`,
    `l_script.rs:193, 203`, `l_precomp.rs:79, 92`, `l_log.rs:76, 97`). They are called through
    `#[link_name]` self-imports (`l_precomp.rs:57-62`). This is x86-64 naked asm, a cross-platform
    blocker for no benefit.
11. **gen-types:** `q3botlib/gen-types/target` is a 256 MB build directory inside the source tree
    (gitignored; q3sv's generator builds under `build/` instead). PORT-REPORT notes the generator has
    not been rerun since `code/` moved. `types.rs` carries 1,040 layout-assertion lines, about 75% of
    them for internal structs.

## C. Removable without losing a degree of freedom

| Candidate | Where | Size | Why nothing is lost |
|---|---|---|---|
| Dead functions + `be_aas_debug` Show tree + `Log_WriteTimeStamped` | B7 | ~1,350 lines | No callers. Dead in id's C build too (DEBUG/bspc-only). Tests that call them go with them. |
| Route-cache read path | `be_aas_route.rs:796-900` | ~105 lines | Can't load a cache (documented). Keep the "file not found" message if logs are compared. |
| 772 `#[no_mangle]` | everywhere | 772 attrs | Only `GetBotLibAPI` is linked by name, and with G4 not even that |
| 7 variadic trampolines + `#[link_name]` self-imports | B10 | ~120 lines | Replace with `cformat!` (Rust calls libc `snprintf`): output stays byte-identical |
| Duplicated `random()` | B9 | ~40 lines | One `crate::rand` with the same libc `rand()` calls (the call order is behaviour: keep it) |
| `PrintUsedMemorySize`, `PrintMemoryLabels`, `AAS_SwapAASData` (empty) and `l_memory` counters (`allocatedmemory`, `totalmemorysize`, `numblocks`, never updated) | `l_memory.rs:19-23, 76-78`, `be_aas_file.rs:35-37` | ~20 lines | Empty or never written |
| AAS compiler (reach/cluster/optimize/write) | `be_aas_reach.rs` (~3,800 of 4,145), `be_aas_cluster.rs`, `be_aas_optimize.rs`, `AAS_WriteAASFile` | ~4,700 lines | **Not free:** loses `bot_forcereachability`/`bot_forceclustering`/`bot_forcewrite` and loading of reachability-less `.aas`. Flagged as a trade-off. |

## D. Idiomatic rewrites

Cheap and mechanical (S):
- `no_mangle`/`extern "C"` trimming, `cformat!`, dead code, one `rand` module.
- `vcopy`/`VectorCopy` etc. on `&[f32; 3]`. Keep the `_d` forms, because the C's double arithmetic is
  behaviour (`shared.rs:140-193`).
- Handles: `botgoalstates`, `botmovestates`, `botweaponstates`, `botchatstates` and `botcharacters` (all
  `[*mut T; MAX_CLIENTS+1]`) become `Vec<Option<Box<T>>>`. The int handle stays the ABI, the storage
  gets owned. About 100 lines each, with the same handle allocation order.

Medium:
- **The Rust boundary (G4).** Replace `botlib_import_t` with `trait BotImport { fn print(&self, kind,
  &CStr); fn trace(..) -> bsp_trace_t; fn fs_*; ... }` and `botlib_export_t` with plain `pub fn`s, or a
  `Botlib` struct with methods. sv_game's `BOTLIB_*` arms call them directly, and q3cl's `PC_*` calls
  `q3botlib::pc::*`.
- **AAS world as owned data.** `aasworld` becomes `AasWorld { bboxes: Vec<aas_bbox_t>, vertexes,
  planes, ..., clusters }`, loaded from the unchanged file: read the lumps into a `Vec<u8>`, then cast to
  `Vec<T>` for the repr(C) POD on-disk types (all little-endian targets) or parse field by field. Check
  the cross-lump indices once at load (face, edge, plane, area, node and reachability numbers), and
  replace `aasworld.X.add(i)` (572 global references, most of the 680 pointer-arithmetic sites) with
  slice indexing. The runtime tables (`areatraveltimes: *mut *mut *mut c_ushort`,
  `clusterareacache: ***`, `portalcache`, `reversedreachability`, `reachabilityareaindex`) become
  `Vec<Vec<..>>`, or flat `Vec`s with offsets. The routing cache LRU (`oldestcache`/`newestcache`
  intrusive list) becomes an index-linked list or `Vec` + generation. The format stays, and the in-memory
  shape is free. Risk: bounds checks in the routing flood (hot); measure with the timedemo plus a bot
  match.
- `l_struct` with typed field tables (B5). `l_libvar` with `Vec` and index handles (B4).

Deep (L/XL):
- Precompiler and script on owned tokens (B6), chat (`be_ai_chat.rs`, 2,695 lines, 173 `*mut`: match
  templates, synonyms and random strings are all linked lists of `GetMemory` blocks with strings packed
  after the struct), weights (fuzzy-logic trees). These are rewrites of data structures with the
  algorithms kept. The pak bot files and UI menus exercise them.
- `ldouble` portability (DoF 5): the x87 `asm!` (`ldouble.rs`, 8 blocks) only exists on x86. Options:
  (a) a software 80-bit float with 64-bit mantissa rounding, about 300 lines, for the 6 operations
  used (`from_u64/i64/f64`, `add`, `sub`, `mul`, `div`, `to_f32/f64/i64`), bit-exact everywhere; (b) a
  test over every number token in pak0-8 and Team Arena's paks (botfiles and menus) showing that f64
  gives the same `to_f32`/`to_f64` results, then switch to f64 and accept a risk only for exotic
  third-party files. (a) keeps DoF 6 intact, (b) is cheaper. Either way, keep x87 behind
  `cfg(target_arch = "x86_64")` as the reference.

## E. unsafe in q3botlib, by cause

*(Shares estimated from the counts in the headline table.)*

| Class | Share | What | Removal |
|---|---|---|---|
| (1) Irreducible FFI | ~3% | libc `rand`/`clock`/`fopen`/`fprintf`/`vsnprintf` (87 calls), x87 asm, the `FILE*` log | One `sys` module. The asm goes with D-ldouble (a). |
| (1') FFI that is not irreducible: the engine boundary | ~5% | 71 `botimport` calls, 150 export slots, `extern "C"` on 848 fns | G4 trait (0% left) |
| (2) Global mutable state | ~25% | 109 `static mut`s, 1,450 references. `aasworld` (572), `aassettings` (82) and `bspworld` (26) dominate. | First a `Botlib` struct in one `static`, reached through one accessor; then pass `&mut Botlib`. botlib makes no Com_Error calls of its own except one (`l_precomp.rs:160`, "out of token space", which can become an error return), so its frames are crossed by longjmp only when an import callback (trace, FS) errors *(inferred)*. Owning Vecs inside the global struct is safe today. |
| (3) Pointers between structs | ~25% | Linked lists (298 `.next`), handle arrays of `*mut`, routing-cache pointer graphs, `*mut libvar_t` caches | Vec/index handles (D) |
| (4) Pointer arithmetic | ~20% | 680 sites, mostly AAS arrays | AAS world as slices (D) |
| (5) C strings | ~20% | 445 `c_char`, 272 string calls, 254 printf-format prints, `token_t.string[1024]` | `&[u8]`/`Vec<u8>` and `cformat!`. Keep signed-char semantics where the C compares bytes. |
| (6) Unions/transmute | ~0% | `memheader_t` (size only), `LongDouble` byte array | Goes with l_memory |

Order and what is left *(inferred)*:
1. Dead code, `no_mangle` and variadic: little unsafe removed, but it shrinks what follows.
2. The G4 boundary: about 92% of unsafe left.
3. AAS world as slices plus routing tables: about 55% left.
4. AI handles, chat and weights as owned data: about 30% left.
5. Precompiler and script, libvar, struct, memory: about 8% left.
6. One `static` holding `Botlib`, or `&mut` passing: about 3% (libc, asm, log).

botlib is the crate where "safe Rust" is reachable without waiting on qcommon.

## F. Test coupling (q3botlib)

- `tests/compare_l.rs` (1,299 lines): calls 64 internal C functions (`cref::ref_*`) and their port twins
  with raw-pointer signatures (script, precomp, struct, libvar, memory, crc, log).
  - `layouts()` checks `size_of` of about 60 types, most of them internal (`aas_t`, `source_t`,
    `script_t`, `token_t`, `define_t`, `libvar_t` ...).
  - Its allocation log (`bt_log_allocs`, `compare_l.rs:302-355`, `q3ref-botlib/src/import.c:99-140`)
    pins the size and order of every `GetMemory` call.
  - **Every D rewrite of the l_* layer breaks this file.** The behavioural replacement: drive both
    through the real entry points, `PC_LoadSourceHandle`/`PC_ReadTokenHandle`/`PC_SourceFileAndLine`
    (token stream plus printed errors), `LoadSourceFile` + `ReadStructure` results, and
    `BotLibVarSet`/`Get`. Drop the allocation log, or reduce it to "no leaks at shutdown"
    (`bt_live_blocks`).
- `tests/compare_api.rs` (893 lines) is already behavioural through `GetBotLibAPI`'s table. It also
  reads `aasworld` counts from both sides (`compare_api.rs:386-501`: numareas, numfaces,
  reachabilitysize, numclusters, numportals) and the port's `itemconfig` (`:75`). With G4 the port side
  needs a small adapter, either the trait called directly or a test-only C-ABI table built from it. The
  counts can come from `AAS_AreaInfo`-style queries or a `pub fn stats()`.
- Other crates' tests reach into botlib internals: `q3ref-cgame/tests/lockstep.rs:248` and
  `q3ref-ui/tests/lockstep/host_mp.rs:759-815` call `q3botlib::l_precomp::PC_*` and assign
  `q3botlib::be_interface::botimport` directly. They follow whatever G4 exposes.
- `q3ref-game`'s lockstep compares every `BOTLIB_*` syscall. That is the right (behavioural) level and is
  unaffected by any of the above as long as sv_game's syscall semantics stay.

---

# Open question: native .so modules through id's C ABI, or a Rust interface?

For these two crates:
- **Keeping the C ABI costs q3sv almost nothing.** `SV_GameSystemCalls` serves the QVM (needed for
  DoF 3) and native modules alike. Only `VM_ArgPtr`'s `entryPoint` branch (qcommon) and the
  `dlopen`/`dllEntry` path (qcommon/q3platform) are native-only.
- **A Rust interface across a dlopen boundary is not available.** Rust has no stable ABI, so a
  dlopen'd Rust module would need `abi_stable`-style shims or the same compiler build. The realistic
  alternative is to **link the native Rust modules statically** into quake3/q3ded (behind a cvar or
  feature, the QVM path kept for mods). What that would let you delete:
  - the six cdylib builds and `dllEntry`/`vmMain` exports;
  - `Sys_LoadDll`;
  - the native branch of `VM_ArgPtr`;
  - for a native qagame, the `isize`-array marshalling of `BOTLIB_*` calls, since q3game could call
    q3botlib's Rust API directly (the 138 `be()` arms in `sv_game.rs` stay for the QVM).
- What it costs:
  - third-party native .so mods (rare on Linux x86-64, and they'd run on 1.32 as QVMs anyway);
  - the q3sv test harness's fake native game (`support.c` via `Sys_LoadDll`), which would need a Rust
    fake;
  - all `#[no_mangle]` collisions must go first: baseq3 vs missionpack modules, `bot_developer`,
    `g_gametype` (B2);
  - each module's globals would be per-process, so a map/mod switch must reset them explicitly instead
    of dlclose/dlopen *(inferred)*.
- The botlib boundary is a separate and easier call: it is internal today and does not need to be C ABI
  under either answer (G4).

---

# G. Top recommendations (ranked by payoff over effort)

1. **Delete botlib's dead code and debug tree, and q3sv's 3 dead functions** (B7, C). About 1,370
   lines. **S.** Risk: low. Removes their cases from `compare_l`/`compare_api`. Nothing reachable
   changes.
2. **Replace all 9 `variadic!` definitions in these crates with Rust-side `snprintf` formatting**
   (`cformat!`). Removes the x86-64 naked-asm dependency from both crates (DoF 5) and the `#[link_name]`
   self-imports. **S.** Risk: low, because the printf output is byte-identical by construction and
   console logs are already compared.
3. **Strip 772 + 139 unneeded `#[no_mangle]` (and `extern "C"` where no C fn pointer is formed); replace
   the qcommon->q3sv and q3sv->client link-time externs with a hook table.** Fixes the unchecked
   signature mismatches (B1) and is required before any static linking of native modules (B2). **S-M.**
   Risk: low. Per-symbol check against the oracles' `support.c`/`shim.c`, which define some names.
4. **Make the botlib boundary Rust** (trait for imports, direct functions for exports). Delete q3sv's
   duplicated botlib types (~1,280 lines), the `fp!` transmute, the `be()` `.unwrap()` calls and q3cl's
   third copy. Keep a C-ABI adapter only in the test crate, to pair with the C oracle. **M.** Risk:
   low-medium. `compare_api` and the cgame/ui lockstep hosts need adapters. QVM `BOTLIB_*` semantics
   are unchanged.
5. **Server containers:** `Vec<client_t>`, `VecDeque` netchan queue (removes the UAF-prone self-pointer
   and the `sv_init.rs:262-268` repair), the snapshot ring as `Vec`, sector chains as `u16` links in the
   same order, and a checked `GameEntities` accessor. Then move `compare_server` from state dumps to
   packets, prints, syscall logs and world queries. **M-L.** Risk: medium, mostly in losing the state
   dumps' sensitivity. Do the test move first, then the refactor.
6. **A validated VM memory view for the syscall dispatcher.** `TRAP_MEMSET`/`MEMCPY`/`STRNCPY`
   (`sv_game.rs:866-884`), `G_FS_READ`/`WRITE`, the `*_BUFFER`/`GET_*` (buffer, size) pairs and
   `G_LOCATE_GAME_DATA`'s array all trust a QVM's (masked pointer, length). The mask bounds the start
   but not the end, so a hostile third-party QVM can write past its data segment. That's an id bug the
   port inherits; ioq3 later added bounds checks. Check `(ptr, len)` against the data segment and stop at
   the bound, the port's rule for undefined input. **M** (shared with qcommon's `VM_ArgPtr`). Risk: low
   for id's and well-behaved QVMs.
7. **AAS world as owned slices and routing tables as Vecs**, the `.aas` format unchanged and indices
   checked once at load. Removes about 35% of botlib's unsafe operations. **L.** Risk: medium (hot
   routing loops; measure with a bot match and the timedemo). `compare_api` keeps working if it reads
   counts via an accessor.
8. **Botlib AI and l_* layer on owned data** (handles, chat lists, weights, libvar, l_struct typed
   tables, precompiler tokens, l_memory gone), plus **`ldouble` made portable**: a soft-float 80-bit, or
   f64 proven equal on all shipped number tokens. First move `compare_l` to the `PC_*`/`ReadStructure`/
   `LibVar` entry points. **L-XL.** Risk: medium. UI menu and botfile parsing is user-visible, but the
   pak-driven tests cover it.

Deliberately not recommended as "free": removing the AAS compiler (about 4,700 lines; it costs three
`bot_force*` cvars and recompiling incomplete `.aas` files), the authorize-server/CD-key paths
(1.32c clients), and changing botlib's libc `rand()` use (the oracle tests seed both sides the same and
compare).
