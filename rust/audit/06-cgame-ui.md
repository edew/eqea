# Audit 6: cgame and ui (q3cgame, q3cgame-mp, q3ui, q3ui-mp, q3uishared) and their oracles (q3ref-cgame, q3ref-ui)

Read-only audit, 2026-12-09, branch port/x64 at 8c4a2dd. No cargo build or test was run.
"Checked" means I read the code or counted it with grep. "Inferred" means a judgement
I did not verify by running anything. Paths are relative to `rust/`.

## 0. Shape of the code (checked)

| Crate | Lines | What it is |
|---|---|---|
| q3cgame | 24,817 | `src/cgame/*.rs`, one module per C file. cdylib + rlib |
| q3cgame-mp | 24 | `#[path = "../../q3cgame/src/cgame/mod.rs"]`, plus build.rs `include!` that sets `cfg(missionpack)` |
| q3ui | 21,803 | q3_ui, 40 modules |
| q3ui-mp | 10,664 | Team Arena ui: ui_main (7,306), ui_players, ui_atoms, ui_gameinfo, ui_local_h. It pulls in q3ui's ui_syscalls/tr_types_h/keycodes_h/ui_public_h by `#[path]` |
| q3uishared | 7,637 | **Not a crate.** A directory that q3cgame-mp and q3ui-mp `#[path]`-include. ui_shared.rs `include!`s four "part" files. Resolves trap_* and DC through `use super::*` |
| q3bg (not mine) | | `#[path]`-included by all six module builds (q_shared_h, bg_public_h, bg_misc, and bg_pmove for cgame) |
| q3ref-cgame | 9.6k Rust + 1.9k C | C oracle (cgame_{baseq3,missionpack}.so), lockstep, layout and unit tests, 11 ub-patches |
| q3ref-ui | 6.8k Rust | C oracle, DWARF-driven lockstep for q3ui and q3ui-mp, 2 ub-patches |

Unsafe counts (grep, lines, shipped crates only):

| | q3cgame | q3ui | q3ui-mp | q3uishared | total |
|---|---|---|---|---|---|
| lines with `unsafe` | 628 | 672 | 346 | 318 | 1,964 |
| fn definitions that are `unsafe` | 595/606 | 557/563 | 217/219* | 260/265 | ~99% |
| `static mut` | 84 | 225 | 194 | 37 | 540 |
| `#[no_mangle]` | 358 | 351 | 189 | 253 | 1,151 |
| `extern "C" fn` | 380 | 407 | 97 | 294 | |
| `*mut` / `*const` lines | 573/292 | 1084/416 | 310/171 | 528/143 | |
| `addr_of_mut!` | 186 | 512 | 123 | 170 | |
| `transmute` / `from_raw_parts` / `union` | 1/0/0 | 0/0/0 | 1/0/0 | 0/0/0 | |
| `as *mut c_void` | | 352 | | | |

\* q3ui-mp's other 136 "fn" lines are declarations in `ui_local_h.rs`'s extern block (see B2).

The "lines with unsafe" figure undercounts by a wide margin. Almost every function is an
`unsafe fn`, so close to all ~49k code lines in these crates run in an unsafe context.

---

## A. Necessary complexity (brief)

- **The vmMain/dllEntry ABI and the numbered syscalls** (`cg_syscalls.rs` 507 lines,
  `q3ui/src/ui_syscalls.rs` 485 lines): needed while modules stay dlopen'd .so files (see
  the open question below). The QVM path (DoF 3) needs the same numbering on the engine
  side, not in these crates.
- **repr(C) for what crosses the engine boundary**: snapshot_t, playerState_t,
  entityState_t, refEntity_t, refdef_t, polyVert_t, glconfig_t, vmCvar_t, gameState_t,
  uiClientState_t, pc_token_t, fontInfo_t, markFragment_t, orientation_t, trace_t. These
  are about 25 structs. The other ~55 module-internal structs (cg_t, cgs_t, centity_t,
  localEntity_t, clientInfo_t, menuDef_t, itemDef_t, displayContextDef_t, menucommon_s,
  uiInfo_t ...) are repr(C) only because of the tests (F).
- **Two builds per module** (`cfg(missionpack)`): MISSIONPACK changes struct layouts and
  the bg item list. Cargo's feature unification is why q3cgame-mp and q3ui-mp are
  separate crates sharing source by `#[path]` (inferred). The 24-line q3cgame-mp shim is
  the cheapest way to do that.
- **The menu-script engine** (ui_shared, cg_newdraw): Team Arena's .menu files in the
  paks (DoF 2) must parse the same way. It uses the engine's precompiler through
  trap_PC_*.
- **Bounded fixed pools whose capacity is observable**: MAX_LOCAL_ENTITIES (512, the
  oldest entry is recycled when full), MAX_MARK_POLYS (256), ui_shared's 1 MB pool
  (UI_OutOfMemory), MAX_MENUS 64. The capacities and their overflow behaviour must stay.
  The containers do not have to be hand-rolled linked lists (D).
- **pmove (q3bg) in cgame prediction**: must stay bit-exact with the QVM (DoF 4). I
  checked that neither bg_pmove/bg_slidemove/bg_misc nor
  cg_predict/cg_playerstate/cg_snapshot calls rand/random/crandom.

### The QVM emulation (commit 367e248)

What it is (checked): `q3cgame/src/cgame/bg_lib.rs` (37 lines: bg_lib's LCG
`rand`/`srand`, `crandom_qvm`, `cos_qvm`), `CENTERPRINT_Y = 143` (`cg_draw.rs:1662`;
used at 6 call sites), float-only arithmetic in `CG_DrawStatusBarHead`
(`cg_draw.rs:445-480`) and `CG_DrawPlayerHead` (`cg_newdraw.rs:351-380`), `srand(0)` in
CG_Init, `q3bg/q_shared_h.rs` `random()` changed to call `super::rand()`, and a 220-line
`q3ref-cgame/ub-patches/12-cgame-qvm.patch` that makes the C oracle do the same.

**Is it needed for a degree of freedom?** No. It serves the **test gate** and visual
consistency:

- cgame's rand only drives cosmetics: particles, gibs, smoke, the head's wobble, sound
  picks. Prediction never calls it (checked above), so DoF 4 does not depend on it.
- The demo-playback requirement (DoF 2) is that id's demos play. It is not that a native
  cgame renders them pixel-identically to the QVM.
- What it buys: `harness/gate.sh` (lines 14-26), with `cgame` in Q3H_NATIVE, compares the
  native cgame's four.dm_68 capture with `ref-a`, which is id's QVM. Before 367e248 that
  comparison had 595/630 frames under 50 dB. After it, the minimum is 50.96 dB.

**What dropping it would cost**:

- Code: about 80 lines in q3cgame plus ub-patch 12.
- The gate would compare the native cgame against a native-C reference instead. The
  `Q3H_REF_CNATIVE=ref-a-cnative` switch already exists, but that capture predates
  367e248 and would have to be remade from the oracle without patch 12. That comparison
  is weaker than the lockstep, which already pins Rust to C bit for bit.
- You would lose "native looks the same as the QVM", which is a nice property, not a
  requirement.

**Recommendation**: keep it, and document it as cosmetic. It is cheap.

- The module-private LCG is better design than libc's `rand`. The seed is no longer
  shared with the engine's libc calls, so playback is deterministic.
- The real cost is the **under 1 dB margin**. The native cgame still computes in double
  everywhere except the head. Any idiomatic rewrite that changes f32/f64 widening (for
  example a glam-style f32 `Vec3`) will:
  - fail the C lockstep (which wants the C's doubles), and
  - move the native-vs-QVM PSNR either way.
- So before any float-touching refactor, decide which oracle cgame floats follow.
  - Option 1: C semantics. The lockstep stays exact. Make the vs-QVM PSNR informational,
    or compare against a remade ref-a-cnative.
  - Option 2: QVM semantics, f32 everywhere. Then the oracle would be cgame.qvm run in
    the engine's interpreter, not the C .so. That is the ~300-site float emulation that
    was declined; XL.
- One smaller point: `random()` reaching the module's `rand` through `super::rand`, with
  an explicit `pub use bg_lib::rand` shadowing the glob import of `q3shared::libc::*`
  (`mod.rs:97`, `q_shared_h.rs:661`), is implicit dependency injection through name
  resolution. It would quietly fall back to libc's rand if the explicit re-export were
  removed. Pass the RNG explicitly, or give q3bg a `rand` hook.

---

## B. Unnecessary complexity

### B1. Dead code (checked by grep for references; only direct deadness was counted)

- **Particle system** (`q3cgame/src/cgame/cg_marks.rs`).
  - The module's own doc (lines 7-10) says only CG_ClearParticles, CG_AddParticles and
    CG_ParticleExplosion are live. CG_ParticleExplosion runs only with
    `cg_oldRocket 0`; the default is 1. CG_NewParticleArea's only call is inside a
    `/* */` comment in `cg_main.rs:1098-1108`.
  - Dead: CG_ParticleSnowFlurry (1087) through CG_ParticleBulletDebris (~1328), and
    CG_AddParticleShrapnel (1383) through CG_ParticleMisc (end, 2054). That is about
    **910 lines**, plus the P_WEATHER/P_BUBBLE/P_BLEED/P_FLAT/... branches of
    CG_AddParticleToScene (509-904) that only dead constructors feed. The total is
    probably 1,100-1,200 lines (inferred).
- **q3ui-mp/src/ui_local_h.rs**: about **460 of 821 lines** are leftovers of q3_ui that
  id left in code/ui/ui_local.h:
  - The extern block, lines 515-821: **162 declarations, none defined in the module**.
    The 9 that grep "finds" occur only in comments.
  - MTYPE_/QMF_/QM_ constants, lines 20-54 (0 uses).
  - menuframework_s ... menutext_s, lines 88-191 (0 uses).
  - uiStatic_t, lines 255-281 (0 uses).
  - Calling any of the declared functions would be a link error, so all of this is pure
    noise.
- **Uncalled functions** (beyond the particles):
  - cgame: CG_BigExplode (`cg_effects.rs:651`), CG_GetMenuBuffer (`cg_main.rs:1191`),
    CG_ClientNumFromName (`cg_newdraw.rs:1921`), CG_LightVerts (`cg_players.rs:2344`),
    UI_DrawBannerString (`cg_drawtools.rs:499`), testPrintInt/testPrintFloat
    (`cg_syscalls.rs:399,404`), 7 unused trap_* wrappers.
  - q3uishared: Menus_ShowByName (part_a:1171), Menu_HitTest (part_b:461),
    Rect_ToWindowCoords (part_b:1592), Menu_GetFocusedItem (part_c:1364),
    Display_GetContext (part_d:1629).
  - q3ui-mp: UI_DrawCenteredPic (`ui_main.rs:807`), UI_DrawNamedPic, UI_UpdateScreen,
    UI_DrawTextBox, UI_CursorInRect (ui_atoms).
  - q3ui: UI_UpdateScreen, UI_DrawTextBox, and ~35 trap_* that only q3ui-mp or nobody
    uses (the file is shared, so they stay).
  - Note: CG_TeamColor is dead in the module but called by name from
    `q3ref-cgame/tests/cg_drawtools_units.rs:188`.
- **The crate roots silence the compiler**: `#![allow(dead_code, unused_imports,
  unused_unsafe, clippy::all)]` in q3cgame/src/lib.rs, q3cgame-mp/src/lib.rs,
  q3ui/src/lib.rs:26 and q3ui-mp/src/lib.rs:31. Removing `dead_code` would list the rest.
  Many items are `#[no_mangle] pub`, so the lint will not catch those; grep is still
  needed.
- **Empty module**: `q3ui-mp/src/ui_util.rs` (8 lines, "the C file defines nothing").

### B2. Duplication

| What | Where | Lines | Notes |
|---|---|---|---|
| tr_types_h.rs | q3cgame/src/cgame/ (177), q3ui/src/ (178) | ~177 | identical apart from the doc comment (diff checked). q3ui-mp reuses q3ui's. The engine has two more copies, in q3cl/src/types.rs and q3renderer/src/types.rs (bindgen, different generator) |
| keycodes_h.rs | q3cgame (125), q3ui (125) | 125 | identical apart from the doc comment |
| refEntity_t/glconfig_t/snapshot_t definitions | q3cgame, q3ui, q3cl, q3renderer, plus q3ref-cgame/tests/lockstep/fields.rs | | **5 copies** of the engine↔module ABI types. playerState_t/entityState_t: q3bg/q_shared_h.rs, q3cl, q3renderer, plus two test copies |
| c_div / c_rem (raise SIGFPE like idiv) | q3ui/src/lib.rs:89-104, q3ui-mp/src/lib.rs:110-125, q3uishared/ui_shared/common.rs | 3 × ~20 | belongs in q3shared |
| ui_players | q3ui/src/ui_players.rs 1,250; q3ui-mp/src/ui_players.rs 1,500 | ~1,200 shared | in the C, the two files differ in 184 diff lines: frametime source, a w/h==0 early return, `(float)M_PI`, two head-file helpers. cg_players.rs repeats the lerp-frame/animation core (CG_RunLerpFrame, SetLerpFrameAnimation, SwingAngles, PlayerAngles, PositionEntityOnTag ...: 11 functions in common under the UI_/CG_ prefixes) |
| ui_atoms | q3ui 1,281 / q3ui-mp 542 | 18 functions in common | AdjustFrom640, DrawHandlePic, FillRect, DrawRect, SetColor, Argv, ClampCvar, CursorInRect ... |
| ui_gameinfo | q3ui 776 / q3ui-mp 342 | 8 functions in common | UI_ParseInfos, UI_LoadArenas/Bots(FromFile), GetBotInfoBy*. qagame's g_bot has a third copy (not checked in detail) |
| proportional font | cg_drawtools.rs 330-646, q3ui/src/ui_atoms.rs 174-~480 | ~300 | the propMap/propMapB tables and UI_DrawProportionalString* |
| syscall boilerplate | cg_syscalls.rs:24-50, ui_syscalls.rs | ~40 | dllEntry, PASSFLOAT, the abort-if-null pointer |
| q3bg compiled 6 times | via #[path] in q3cgame(-mp), q3ui(-mp), q3game(-mp) | | needed for the cfg split and the `super::*` name injection (B3). Not source duplication, but it hides the interface |

### B3. Port scaffolding that no longer serves a purpose

- **Stale conventions in the module docs.** These describe a half-ported state that no
  longer exists:
  - `q3cgame/src/cgame/mod.rs:13-21`: "While a C file is not ported it is compiled into
    the module (build.rs lists it) ... the rest are exported so the C still in the module
    links against them".
  - `q3ui-mp/src/lib.rs:17-19` and `ui_local_h.rs:6-7`: "the C files not yet ported".
  - `q3uishared/ui_shared.rs:15-16`: "CMakeLists.txt defines".
  - `q3ref-ui/tests/lockstep/state.rs:7-8`: "a static of a file not yet ported".
- **Intra-crate linking through C symbols**: `cg_main.rs:28-40` declares
  CG_KeyEvent/CG_MouseEvent/CG_EventHandling and `static mut
  drawTeamOverlayModificationCount` as `extern "C"`, and `cg_newdraw.rs:30-33` declares
  `cgDC` the same way. All of these are defined in the same crate. Use ordinary Rust
  paths.
- **About 1,100 `#[no_mangle]` exports per module set where the engine needs 2**
  (vmMain, dllEntry). They exist for the tests and the former C. Reasons left: the
  lockstep finds globals by C name, the unit tests call functions by symbol, and
  function pointers are compared by name (F).
- **The variadic `Com_Error`/`Com_Printf`/`CG_Printf` in every module** (naked-asm
  `q3shared::variadic!`; `cg_main.rs` `mod` near line 470, `ui_shared/part_a.rs:340`).
  They exist because q3shared's q_shared.c port calls `Com_Error`/`Com_Printf` as
  link-time C symbols (`q3shared/src/q_shared.rs:48-52`), and each module must supply
  them. A Rust callback (set once at dllEntry or CG_Init) would remove the naked asm from
  the modules. The format strings must still go through a printf-compatible formatter so
  console text stays byte-identical.
- **ui_shared split into `include!`d parts** (`q3uishared/ui_shared.rs:27-31`). The split
  exists because of file size during the port, and because "the lockstep tests match
  statics by `ui_shared::<name>`". It could become normal submodules once the tests stop
  matching by path (F).
- **q3uishared is a #[path] directory, not a crate.** Its contract with the includer
  (trap_PC_ReadToken, trap_Cvar_*, trap_Key_IsDown, trap_Cmd_ExecuteText, trap_Print,
  Com_Printf, and the DC global) is implicit through `use super::*`.
- **`genfields.py` is stale**: `q3ref-cgame/tests/lockstep/genfields.py:15` reads
  `q3cgame/src/cgame/ui_shared_h.rs`, which moved to `q3uishared/` in 1c7a751.
  Regenerating fields.rs would fail. fields.rs itself is still consistent: its structs
  are checked against the C layout.
- **Tie-order dependence on glibc qsort**: q3ui/src/lib.rs:129 and
  q3ui-mp/src/ui_main.rs:3332 call it on purpose ("same algorithm, same order of ties").
  That ties visible sort order to the platform libc, which is a cross-platform hazard
  (DoF 5, later). Better: sort with an explicit tiebreak that reproduces today's order on
  the lockstep cases. Inferred; not checked how often ties actually occur.

### B4. C-isms with no reason left (all module-internal, no ABI involved)

- **q3ui menu framework**:
  - `menucommon_s` with `callback/statusbar/ownerdraw: Option<extern "C" fn(*mut
    c_void, ..)>` (`q3ui/src/ui_local_h.rs:74-92`).
  - `menuframework_s.items: [*mut c_void; 64]` (line 64).
  - Item kinds as `MTYPE_*` ints, with switch-and-cast dispatch at
    `ui_qmenu.rs:1132-1150` (init), `1292-1310` (draw) and `1384-1392` (key).
  - Menu ids as `const ID_*: c_int` (233 of them), matched after casting `*mut c_void`
    to `*mut menucommon_s` (`ui_ingame.rs:74-98` is typical).
  - 352 `as *mut c_void` casts, mostly `Menu_AddItem(&mut m.menu, addr_of_mut!(m.x) as
    *mut c_void)`.
  - 26 menus are `static mut s_<menu>` structs that are zeroed and refilled on each open.
- **ui_shared**:
  - `displayContextDef_t` is a table of **49 function pointers** (63 fields), called as
    `(*DC).X.unwrap()(..)` at **163 sites** in part_a-d.
  - `itemDef_t.typeData: *mut c_void` is cast by item type (73 sites).
  - Hand-rolled keyword hash with intrusive `next` pointers (`part_d.rs:32-90`).
  - A bump-allocator memory pool plus a string pool (`part_a.rs:94-137`, ~220).
- **cgame**:
  - Intrusive doubly linked free/active lists over fixed arrays for local entities
    (`cg_localents.rs:~19-75`), mark polys (`cg_marks.rs:55-130`) and particles.
  - `cg.snap`/`cg.nextSnap` are raw pointers into `cg.activeSnapshots`
    (`cg_local_h.rs:404-407`).
  - `cg_solidEntities: [*mut centity_t; 256]` (`cg_predict.rs:17-23`).
  - vmMain passes 13 `c_int`s, and enum values travel as ints (`cg_main.rs:63-107`).
- **Strings**: about 4,400 lines touch `c_char`/`c!()` across the four crates.
  - Command dispatch is chains of `Q_stricmp(name, c!("..")) == 0`: 50 in
    `q3ui-mp/src/ui_main.rs` UI_RunMenuScript (line 3822 on).
  - `static mut` char buffers are returned as `*const c_char`: CG_Argv `cg_main.rs:492`,
    `va`.
- **Out-params in shared helpers**: `CG_AdjustFrom640(*mut f32 ×4)`,
  `CG_GetColorForHealth(.., hcolor: *mut vec_t)`, `*mut vec_t` for all vector math (the
  mod.rs convention).

---

## C. Removable without losing a degree of freedom (concrete)

| # | Candidate | Size | Why nothing is lost | Test impact |
|---|---|---|---|---|
| C1 | q3ui-mp ui_local_h.rs dead extern block (515-821), MTYPE/QMF/QM consts (20-54), q3_ui menu structs (88-191), uiStatic_t (255-281) | ~460 | nothing defines or uses them | none: q3ref-ui reads the C's DWARF, not these types |
| C2 | Dead particle constructors and their scene branches in cg_marks.rs | ~900-1,200 | never called. CG_ParticleExplosion stays (cg_oldRocket 0) | none: particles[] is not in the lockstep object list (`q3ref-cgame/tests/lockstep.rs:365-405`) |
| C3 | Other dead fns (B1 list), ui_util.rs | ~250 | uncalled | CG_TeamColor is used by a unit test |
| C4 | Duplicate tr_types_h.rs/keycodes_h.rs (keep one, e.g. in q3uishared or a new abi module) | ~300 | identical | genfields.py headers path |
| C5 | c_div/c_rem ×3 → q3shared | ~40 | identical | none |
| C6 | Intra-crate `extern "C"` declarations (cg_main.rs:28-40, cg_newdraw.rs:30-33) → `use` | ~15 | same symbols | none |
| C7 | Stale doc paragraphs (B3) | ~40 | documentation only | none |
| C8 | `#![allow(dead_code, unused_unsafe)]` at the crate roots → remove, then fix what the compiler reports | ? | lint only | none |

Total certain: about 2,000 lines, all at low risk.

---

## D. Rewrites into idiomatic Rust

All of these are module-internal: no DoF ties any of them to C layout. Each breaks the
**state** half of the lockstep, so F's migration must come first. Behaviour stays
checkable through the syscall stream and the PSNR/maps gates.

1. **Typed safe trap layer** (cheap, mechanical). Example:
   `trap_Cvar_VariableStringBuffer(name: &CStr, buf: &mut [u8])` and
   `trap_R_AddRefEntityToScene(&refEntity_t)`, in `cg_syscalls.rs`/`ui_syscalls.rs`. The
   `isize` marshalling stays inside those two files. Since `Syscall` is the only real
   FFI, this confines class (1) to about 1,000 lines. The syscall stream is unchanged, so
   no test is affected.

2. **Owned module state** (deep).
   - cgame: `cg`, `cgs`, `cg_entities`, `cg_weapons`, `cg_items`, the cvars (89/101
     `vmCvar_t` statics via `vm_cvars!`), lagometer, the mark/local-entity pools,
     cg_pmove ... (`cg_main.rs:111-126` and 40 more statics) become fields of
     `struct CGame`.
   - vmMain takes the one `static` cell once and passes `&mut CGame` down. There are
     2,631 `cg.`/`cgs.` references to rewrite (1,491 + 1,140). Mechanical, but every
     signature changes.
   - The same applies to `uiInfo` (943 references) plus ui_shared's statics, and to
     q3ui's `uis` (196) plus 26 `s_<menu>` statics.
   - The single-threaded vmMain entry makes `&mut` sound. Two constraints:
     - (a) trap_Error/CG_Error leave the module by the engine's longjmp
       (`qcommon/src/abortframe.rs`), so hold no Drop values on the stack across traps,
       as today.
     - (b) ui_shared's DC callbacks re-enter the host module, so DC must become a trait
       method on the same `&mut` (see 4), not a global.
   - An owned state also replaces the "native module stays loaded, so reset by hand"
     fix-ups (`srand(0)` in CG_Init, function-local statics in CG_DrawFPS
     `cg_draw.rs:746-754`, ui_shared's pool) with plain construction on CG_INIT/UI_INIT.

3. **Containers**.
   - Local entities and mark polys become a fixed-capacity `VecDeque`, newest first, with
     the oldest evicted when full. Iteration order (oldest to newest) must be kept,
     because it is the order of trap_R_AddRefEntityToScene calls, which is behaviour.
   - Snapshot pointers become indices `[snapshot_t; 2]` plus `usize`.
   - `cg_solidEntities` becomes `ArrayVec<u16, 256>` of entity numbers.
   - ui_shared's keyword hash becomes a `match` on the keyword or a static `phf`/HashMap.
     Keywords are unique, so lookup is equivalent (inferred from the tables).
   - UI_Alloc's pool becomes owned `Vec`/`Box` with a byte budget that keeps
     UI_OutOfMemory's threshold.
   - Effort M per item. The behaviour is checked by the syscall stream.

4. **ui_shared as a real crate**.
   - `trait DisplayContext` with 49 methods, implemented by cgame (`cgDC` today,
     CG_LoadHudMenu) and by ui (`uiInfo.uiDC`). Generic or `&mut dyn` instead of
     `(*DC).X.unwrap()(..)`.
   - `typeData` becomes `enum TypeData { ListBox(ListBoxDef), EditField(EditFieldDef),
     Multi(MultiDef), Model(ModelDef), None }`.
   - `menuDef_t.items: [*mut itemDef_t; 96]` becomes `Vec<ItemDef>` with the count
     capped.
   - That deletes the `#[path]` includes and the `use super::*` contract. Effort L. The
     risk is in script parsing; the menu files are DoF 2 data, and the lockstep_mp
     scripts cover them.

5. **q3ui menu framework**:
   ```
   enum ItemKind { Slider{..}, Action, SpinControl(List), Field(Field), Radio{..},
                   Bitmap(Bitmap), Text(Text), ScrollList(List), PText(Text), BText(Text) }
   struct Item { common: Common, kind: ItemKind }
   ```
   - Each menu is a struct owning `Vec<Item>` and a per-menu `enum Id`.
   - Callbacks become `fn(&mut Ui, Id, Event)`.
   - The menu stack becomes `Vec<MenuId>` instead of `[*mut menuframework_s; 8]`.
   - This removes the 352 `*mut c_void` casts and the MTYPE switches. Effort L: 40 files,
     ~21.8k lines, but each menu is independent. The behaviour is checked by
     q3ref-ui/tests/lockstep.rs's syscall stream; its scripted mouse moves target items
     from the C's state, which is the remaining coupling.

6. **Strings**.
   - `c!()` plus `*const c_char` become `&CStr`/`&[u8]`.
   - Fixed buffers (`[c_char; N]`, where N is part of the protocol or a cvar
     string size) become `[u8; N]` with safe `strncpyz(&mut [u8], &[u8])` helpers in
     q3shared.
   - Command dispatch becomes `match name.to_ascii_lowercase()` or a static table (cgame
     already uses a table, `cg_consolecmds.rs:349-438`).
   - Mechanical, M per crate. Keep printf-style formatting through one formatter, not
     Rust `{}`: console text is compared byte for byte.

7. **Shared player-model code**: one module, parameterised by frametime source and the
   mp head-file lookup, serving cgame and both uis. Effort M. The risk is moderate: the
   versions differ slightly (B2).

Cheap and mechanical: 1, C1-C8, most of 6. Deep: 2, 4, 5 (and 3 for the pools).

---

## E. unsafe by cause, and how to remove it

Indicator counts (grep, non-comment code lines, excluding `_h.rs`): lines touching
module globals (cg./cgs./uiInfo./uis./DC./s_*) about 3,700; raw derefs `(*x` about
5,300; `c_char`/`c!()` about 4,400; trap_* calls about 2,460; `.add/.offset` pointer
arithmetic about 860 (noisy). The class shares below are my estimates of the
unsafe-requiring operations, not exact measurements.

| Class | Share (est.) | Where | How to remove or confine |
|---|---|---|---|
| (1) irreducible FFI | ~5% | dllEntry/vmMain, the `Syscall` varargs pointer, libc (vsnprintf, qsort, raise) | D1: confine to cg_syscalls.rs/ui_syscalls.rs and one printf shim. Gone entirely with a Rust interface (open question) |
| (2) global mutable state | ~40% | 540 `static mut`, and the reason ~99% of fns are `unsafe fn` | D2: one owned state per module |
| (3) raw pointers between module structs | ~20% | centity/clientInfo/snapshot pointers, menu parent and item pointers, typeData, DC, intrusive lists | D3/D4/D5: indices, enums, Vec |
| (4) pointer arithmetic over buffers | ~10% | `.add/.offset` over arrays and strings, the pools | slices and iterators, together with (3) and (5) |
| (5) C strings | ~20% | char* params, Q_strncpyz/strcat/va, static return buffers | D6 |
| (6) unions/transmute | ~0% | 2 transmutes | — |
| (7) other | ~5% | c_div raise, zeroed() statics | falls out of the steps above |

Order and the fraction of today's unsafe left after each step (estimates):

0. Make the tests refactor-tolerant first (F, G1). No change.
1. Typed trap layer: ~95% left. Call sites still pass pointers to globals.
2. Owned state: ~55% left.
3. Indices, enums, Vec for the inter-struct pointers and pools: ~30% left.
4. Strings and slices: ~5-10% left (FFI boundary plus the printf shim).
5. A Rust module interface (if chosen): ~0% in the modules.

Cost: steps 2 and 3 are the bulk, L-XL across these crates, about 65k lines touched.

---

## F. Test coupling

What survives an internal refactor is **behaviour**:

- the vmMain return values and the syscall stream. Strings, floats by bits, and renderer
  structs (refEntity_t, refdef_t, polyVert_t) are compared by content.
- the harness gates (avidemo PSNR, maps, net, botmatch).

What pins internals:

| Test | Compares | Pins | Migration |
|---|---|---|---|
| q3ref-cgame/tests/lockstep.rs + lockstep/host.rs (behaviour half) | vmMain calls, every syscall, normalised | the order of renderer and sound calls (behaviour, fine). **Five syscalls name their pointer argument by module object**: CVAR_REGISTER, CVAR_UPDATE, CVAR_VARIABLESTRINGBUFFER, ARGV, ARGS (`host.rs:722-730, 835-871`). Example: `cg_main.rs:494` "named as the C's static, which the lockstep sees passed to trap_Argv" | compare those args by content, or ignore the address. ~20 lines in host.rs |
| q3ref-cgame lockstep state half (`lockstep.rs:365-424`, `compare_state` 458) | ~45 named objects (cg, cgs, cg_entities, cg_weapons, cg_items, pools, cg_pmove, cvarTable, lagometer, proxTime, previousTimes, randSeed; mp adds cgDC, Menus, menuStack ...), walked field by field with C layout via **fields.rs (4,017 lines, generated from the Rust header modules)** | names, sizes, C layout of every internal struct, function-pointer names in cgDC, and pointer targets by object name. A global present in only one module **fails** | `LOCKSTEP_STATE=off` already exists. Longer term: a test-only export in the Rust module (`#[cfg(feature="lockstep")] fn lockstep_state() -> Vec<(path, V)>`) that maps the new state to the C's field paths, so the comparison stays where wanted |
| q3ref-cgame/tests/layout_{baseq3,missionpack}.rs + layout_*.in (1,761) + src/layout.c (1,771) | size_of/offset_of of **every** struct in cg_local.h, cg_public.h, tr_types.h, ui_shared.h | internal layouts (cg_t ...) as well as the ABI ones | keep only the ABI structs (~25) |
| q3ref-cgame/tests/cg_{drawtools,info,scoreboard}_units.rs (~590 + units/common.rs 303) | internal functions called by C symbol and C signature (CG_DrawStringExt, CG_FadeColor, CG_TeamColor ...), with cg/cgs poked by symbol | `#[no_mangle]` names and C signatures of internal functions | keep the C-ABI name on a thin wrapper under a test feature, or drop them in favour of lockstep coverage (they predate the lockstep) |
| q3ref-ui/tests/lockstep.rs, lockstep_mp.rs + lockstep/{host,host_mp}.rs | vmMain plus syscalls; vmCvar_t pointers named by object (`host.rs:714-724`, 1291, 1308) | cvar globals by name | as for cgame |
| q3ref-ui lockstep state (`lockstep/state.rs`, `dwarf.rs`) | **every** global and static of the C module (from its DWARF), found in Rust by C name or by Rust path `<crate>::<file>::<fn>::<name>`; pointers by object or function name (with a C tokenizer to fold rustc-merged functions, `state.rs:38-65`) | globals' names, module paths, sizes (a size mismatch **fails**, `state.rs:340-358`), callback function names | **No `off` switch** (only call/step, `lockstep.rs:736`); add one. Hazard: a global that is renamed or moved becomes "unmatched", which is **only printed** (`lockstep.rs:746-751`). Refactors silently shrink coverage. Pin the unmatched count or list |
| harness/gate.sh (native cgame vs ref-a) | PSNR ≥ 50 dB against the QVM capture | the float mix (margin under 1 dB) | see A, the QVM emulation |

In short: the lockstep tests' **syscall halves are behavioural and should be kept as
they are**, after relaxing the five or six pointer-by-name arguments. Their **state
halves, the layout tables and the unit tests** are what block D2-D5. They can move to the
behavioural level, or to a test-only state export, at a cost of about M.

---

## Open question: id's C ABI for native modules, or a Rust interface

For these crates (the engine side is another auditor's):

- **Keep the C ABI** (dlopen'd .so, vmMain/dllEntry):
  - You keep cg_syscalls.rs/ui_syscalls.rs, vmMain's 13-int dispatch, PASSFLOAT, the
    variadic Com_Error/Com_Printf exports, and repr(C) on the ABI types.
  - Third-party x86-64 native modules would be the gain. 1.32 shipped no x86-64 modules.
    Only ioquake3-era mods built for x86_64 with a compatible syscall table could load
    (inferred; I did not check ioq3's numbering).
- **Rust interface** (traits `CgameExports`/`CgameImports` and `UiExports`/`UiImports`;
  modules linked into the engine or loaded as Rust dylibs):
  - Deletes about 1,000 lines of trap wrappers and the two vmMain dispatchers, the
    `Syscall` pointer, PASSFLOAT, the module-side variadic! definitions, and most of the
    1,151 `#[no_mangle]`s.
  - CG_Error could return `Err` to the engine instead of longjmp'ing through module
    frames (`qcommon/src/abortframe.rs`, x86-64 asm). That helps DoF 5.
  - With static linking, module state must be reset by construction on init rather than
    by reloading, which D2 gives anyway.
  - The QVM path is unaffected (DoF 3): the engine keeps its numbered dispatcher for
    .qvm.
  - To keep DoF 6, keep a **test-only C-ABI adapter** (today's cg_syscalls.rs and vmMain,
    behind a feature) so the lockstep can still drive the Rust module against the C
    oracle's ABI.

---

## G. Top recommendations (payoff over effort)

1. **Delete the certain dead code and copies** (C1-C8: q3ui-mp's 460 dead header lines,
   ~1k dead particle lines, duplicate tr_types/keycodes, c_div ×3, intra-crate externs,
   stale docs, the `allow(dead_code)` at the crate roots, the genfields.py path). Effort
   **S**. Risk: very low; the lockstep does not see any of it.
2. **Make the differential tests refactor-tolerant** before any rewrite:
   - add LOCKSTEP_STATE=off to the ui lockstep;
   - compare the 5-6 pointer arguments by content;
   - fail on growth of the "unmatched" list;
   - cut the layout tests down to the ~25 ABI structs;
   - decide the unit tests' fate.

   Effort **M**. Risk: low; it slightly weakens state checking until a test-only state
   export replaces it.
3. **Typed safe trap layer** in cg_syscalls.rs/ui_syscalls.rs. Effort **S-M**. Risk:
   low; the syscall stream is identical.
4. **Decide the float oracle for cgame** (C double vs QVM float) and write it down. Keep
   the bg_lib LCG, the centre-print constant and the float head; they are cheap and the
   LCG improves determinism. Effort **S** (decision), XL if you go to QVM-exact floats.
   Risk: a float-touching refactor fails the gate or the lockstep without it.
5. **Owned module state** (CGame, UiInfo, Uis plus per-menu state). This is the biggest
   unsafe reduction (~40% of ops, and nearly every `unsafe fn` signature). Effort **L**.
   Risk: medium (re-entrancy through DC, longjmp on errors); needs 2 first.
6. **ui_shared as a crate with `trait DisplayContext` and `enum TypeData`**, replacing
   the #[path] includes. Effort **L**. Risk: medium, in menu-script parsing;
   lockstep_mp covers it.
7. **q3ui menu framework → enums, Vec and id enums**. Effort **L**. Risk: medium-low;
   each menu is independent and the ui lockstep's syscall stream checks it.
8. **One shared player-model/animation and proportional-font module** across cgame,
   q3ui and q3ui-mp, and one ABI-types crate for the engine and modules (with the
   q3cl/q3renderer owners). Effort **M** (modules) / **L** (ABI crate). Risk: moderate;
   the small C differences have to be kept.
