# Audit of the Rust port (2026-12-09, port/x64 at 8c4a2dd)

Seven read-only reviews covered the whole workspace: about 254k lines of
shipped Rust and 103k lines of tests and oracles. Each one's full findings,
with file:line references, are in [audit/](audit/) (01–07). The brief they
worked to is [audit/00-brief.md](audit/00-brief.md). This page is the
synthesis: what is wrong at the root, what can go for free, what needs a
decision, and in what order to do the rest.

## The short version

- **The port is C written in Rust syntax.** In most crates 90–99% of
  functions are `unsafe fn`, so "8.5k lines contain `unsafe`" understates
  it: nearly all code runs in an unsafe context. The workspace has roughly:
  - 2,700 `static mut` items (counting extern-block declarations of
    other crates' globals);
  - 5,000 `#[no_mangle]` exports;
  - 1,209 cross-crate calls that go through the linker with no type check.
- **Five root causes explain almost all of it.** Each has a known fix, and
  the fixes have a natural order (below):
  1. Linking by symbol.
  2. Duplicated ABI types.
  3. `Com_Error`'s longjmp.
  4. Global state.
  5. Tests pinned to internal layout.
- **About 18–23k lines can be deleted with no capability lost:** dead code,
  port scaffolding, a 4,588-line OpenGL pointer table for a renderer that
  uses 65 GL functions, unused generated declarations, and duplicate
  struct copies. That is 7–9% of the shipped code, mostly in small
  low-risk steps.
- **A further ~20k lines depend on four decisions that are yours** (below).
  The largest is whether to keep id's C interface for native game modules.
- **Bugs found:**
  - one port bug: a memory leak on every QVM error;
  - several inherited from id's C, including a QVM memory escape that
    matters for downloaded mods;
  - one fidelity gap: no overbright lighting.
- **Unsafe can get down to about 5%**, being the real boundaries: Vulkan,
  SDL, libc and the QVM image. The path there is long, though: the last
  two phases are large and medium-to-large rewrites. Phases 0–3 (weeks, not
  months) remove the structural causes and most of the risk. The deep
  ownership work is best done crate by crate, driven by whichever part of
  the game you want to iterate on first.

## Root causes

**1. Linking by symbol instead of by Rust path.** Crates call each other
through hand-written or generated `extern "C"` declarations that the linker
resolves to `#[no_mangle]` definitions:
- 1,209 such declarations across crates;
- 822 in q3renderer's `protos.rs`, 717 of them never used, 243 pointing at
  the renderer's own modules;
- 159 in q3cl.

The compiler checks none of them, and 9 have already drifted on return
type. They're ABI-compatible today, but nothing would catch the next one.

The only real reason left is dependency cycles: qcommon calls 55 symbols
*up* into the client, server and platform (`Sys_*`, `CL_*`, `SV_*`). The
other reasons are gone: C that linked against half-ported Rust, and tests
calling by C name.

A side effect: `#[no_mangle]` switches off rustc's dead-code lint, which is
why so much dead code went unnoticed. The game modules export 1,084, 546
and 477 symbols where the engine needs two (`dllEntry`, `vmMain`).

**2. Five or six copies of every shared struct.** 160 struct names are
defined in more than one file, for 339 redundant definitions. Examples:
- `playerState_t`, `entityState_t`, `usercmd_t`, `trace_t`: 5 shipped
  copies each;
- `cvar_t`, `netadr_t`, `glconfig_t`: 6 each;
- botlib's types: 3 copies, so q3sv has to `transmute` the botlib import
  table between them.

Where the copies come from:
- three crates run bindgen at build time on headers that will never change;
- four separate gen-types projects;
- hand copies.

Only bg_public.h varies between baseq3 and Team Arena, so one frozen ABI
types crate can serve every crate. The build-time bindgen also makes a
shipping build need libclang, GNU `patch` and the `upstream/` submodule.

**3. `Com_Error` is a hand-written setjmp/longjmp in x86-64 naked asm.** It
jumps over engine frames, the QVM interpreter and native module frames.
That has three consequences:
- **No owned Rust value is safe across anything that can raise.** That
  rules out `Vec`, `Arc` or `Box` in most functions, which is why the port
  stayed with raw pointers. One instance is already a bug (the leak below).
- **It blocks every other platform:** Windows and aarch64 need different
  register sets.
- **Unwinding can't replace it:** the build is `panic = "abort"`, and
  unwinding through C module frames is unsound.

Three facts shape the fix:
- `ERR_FATAL` (71 sites) exits and needs no propagation.
- The ~200 recoverable sites need `Result` up most of the call tree.
- While native modules keep id's C ABI, a jump across module frames is
  irreducible. It can be confined to the one call into the module.

There are also 53 naked-asm variadic definitions (`Com_Printf`, `va`, ...).
They exist because C used to call them; every caller is Rust now. Only
`VM_DllSyscall` must stay variadic, and only while native modules keep the
C ABI.

**4. Global mutable state everywhere.**

| Crate | `static mut` |
|---|---|
| qcommon | 187 |
| q3cl / q3sdl | 943 (684 of them the qgl table) |
| q3renderer | 183 (plus 482 extern statics) |
| q3game | 143 |
| q3botlib | 109 (`aasworld` is referenced 572 times) |
| cgame and ui | 540 |
| q3sv | 44 |

Add intrusive linked lists through raw pointers, hunk-allocated pointer
graphs, and 354 `static mut x: *mut cvar_t` cvar handles spread across
crates. Moving this into owned structs is the bulk of the work.

Two things make it harder:
- **re-entrancy:** `trap_BotUserCommand` and `trap_DropClient` call back
  into `vmMain` from inside a syscall, which rules out one long-lived
  `&mut Game`;
- **the longjmp** (cause 3).

**5. Tests pinned to internal layout.** Of about 440 tests:
- 26% check only outputs;
- 57% also compare internal state byte for byte: globals, struct fields,
  zone and hunk bytes, `clipMap_t`, `vm_t`, every global of the game
  modules (generated `fields.rs` files of 4–5k lines);
- 15% call internal functions by ELF symbol name.

Any refactor of internals breaks them, even when behaviour is unchanged.
Two features of the tests make the fix cheap:
- In most tests the state comparison can be switched off and what's left
  still checks behaviour: syscall streams, bytes on the wire, frames,
  printed text.
- The gate against id's 1.32c binaries is fully behavioural and survives
  any refactor.

The tests must move first, or the refactors will fight them.

## Bugs and gaps found

| What | Where | Origin | Severity |
|---|---|---|---|
| QVM error leaks 1–3 MB. `VM_CallInterpreted` holds an `Arc` clone across code that can longjmp, so every ERR_DROP while a QVM runs leaks the prepared code | qcommon vm_interpreted.rs:531 | **port** | medium (each map error or kick leaks) |
| A downloaded QVM can write past its memory. Syscalls taking (pointer, length) check the start but not the end: `TRAP_MEMCPY`/`MEMSET`/`STRNCPY`, `FS_Read`, the `*_BUFFER` calls | q3sv sv_game.rs:866-884, cgame/ui dispatchers, `VM_ArgPtr` | id (ioquake3 later fixed it) | **high for untrusted mods** |
| No overbright lighting ever. SDL3 has no gamma ramps, so `deviceSupportsGamma` is always 0, and the renderer turns overbright off. id's 1.32 fullscreen on real hardware is brighter | q3sdl sdl_glimp.rs:389, q3renderer tr_image.rs:2173 | port (SDL3) | fidelity; fix with a gamma/overbright pass in Vulkan |
| A crash exits with status 0. The signal handler catches SIGSEGV/SIGABRT (a Rust panic is SIGABRT here), tears down Vulkan inside the handler, then calls `Sys_Exit(0)` | q3platform linux_signals.rs:17-30 | id | low; hides crashes from scripts |
| Key-up timestamp is the address of libc's `time()`, so the last frame of each key release gets a garbage time | q3cl cl_keys.rs:1120 | id | low (local input feel) |
| Native pmove is bit-exact to gcc-compiled C, but not to the QVM: 1 ulp in a trace | q3ref-game tests/lockstep.rs:121 | inherent | see decision 2 |
| 9 cross-crate signatures drifted; `bot_developer` and `g_gametype` are exported by both botlib and q3game, so static linking would fail | audit 01 §0, audit 04 | port | latent |
| 42 test files skip silently when the paks are missing, so a run without data reports PASS. `genfields.py` points at a moved file, so `fields.rs` can't be regenerated | audit 07, audit 06 | port | test hygiene |

## Deletable without losing a degree of freedom

The degrees of freedom kept are:
1. Network protocol 68 with id's 1.32c.
2. id's data.
3. QVM mods.
4. Native-vs-QVM gameplay parity.
5. Vulkan, SDL3 and Linux, without blocking cross-platform.
6. The ability to keep checking against id's C.

| What | Lines | Detail |
|---|---|---|
| qgl pointer table trimmed to q3vk's 69 functions, or replaced by a Rust `Gl` trait | 3,700–6,000 | audit 02 #1, 03 #1 |
| Unused generated declarations (renderer `protos.rs`) and duplicate struct copies (q3cl/q3renderer `types.rs`, q3sv's botlib copy) | 7,000–9,000 | audit 01 C, 04 #4 |
| Dead code: sound compression, non-32-bit RoQ, botlib debug drawing and 69 unreferenced functions, cgame particles, q3ui-mp header leftovers, 70 unreferenced exports in qcommon/q3shared, compiled-VM leftovers, IPX, CD path, journaling, platform stubs | ~6,000 | audits 01, 03–06 |
| Renderer paths Vulkan never takes: SMP, Voodoo/GLHW branches, hardware gamma, display lists | ~550, plus ~15 tests | audit 02 #3 |
| Port scaffolding: self-`extern "C"` declarations, empty header modules, 36 uncalled trap wrappers, the 4 gen-types projects, 10 copies of the oracle build logic, xtask's C sanitizer flags | ~3,000 | audits 01, 05, 07 |
| zlib inflate port, replaced by `miniz_oxide` (already a dev-dependency); the pk3 format and checksums are unchanged | 1,500 | audit 01 C |

Total: about 18–23k lines (estimates from grep and reading; the detailed
audits give file:line for each). Each item is small (S) and low risk. The
tests that only exercise the deleted code go with it.

## Decisions for you

1. **Native game modules: keep id's C ABI, or link them as Rust?**
   *Recommendation: link them as Rust and drop third-party native `.so`
   loading.*
   - Every native Quake III mod that ever shipped is 32-bit x86, so an
     x86-64 engine can't load it anyway.
   - What is lost is only mods recompiled for x86-64 against id's SDK,
     plus swapping a module without rebuilding the engine.
   - QVM mods are unaffected.
   - It deletes:
     - the modules' `trap_*` packing layers (~1k lines per module family);
     - `PASSFLOAT`;
     - `VM_DllSyscall` and all variadic machinery;
     - `Sys_LoadDll`;
     - the native branch of `VM_ArgPtr` (an integer-to-pointer cast with
       no provenance);
     - the longjmp across module frames, which makes a fully `Result`-based
       `Com_Error` possible.
   - It also lets the modules' 2,000+ exports become ordinary Rust items.
   - Cost: the module lockstep tests load the Rust module as a `.so` beside
     id's C. A C-ABI adapter must stay, test-only, behind a feature.
2. **Which float behaviour do pmove and cgame follow?**
   *Recommendation: keep gcc-C exactness as the tested contract, and treat
   QVM parity as a bounded-difference test.*
   - Today they follow gcc-compiled C (testable against the oracle). They
     differ from the shipped QVM by 1 ulp.
   - Matching the QVM would mean emulating lcc's float behaviour (about 300
     sites). It would remove the gcc-C oracle for pmove.
   - cgame's margin over the 50 dB gate is under 1 dB, so any float-touching
     refactor needs this settled first.
3. **JPEG decoder: write a small safe decoder, or keep the 15.8k-line
   translation?** *Recommendation: write it.*
   - id's data only uses the baseline path (float IDCT, fancy upsampling).
   - jpeg-decoder and zune-jpeg aren't pixel-exact: 5 of 1,132 files
     matched.
   - A safe ~1.5k-line decoder copying jpeg-6's arithmetic can be checked
     pixel for pixel against the existing oracle on all 1,132 files: −13k
     lines, −270 unsafe fns.
   - The encoder (screenshots) could use a crate, since nothing compares
     screenshots. The "pixel-exact only" rule never covered it.
4. **The in-engine AAS compiler (4,700 lines).** *Recommendation: keep it,
   isolated in its own module, and revisit later.*
   - It is reachable only through the `bot_force*` cvars, or for an `.aas`
     file with no reachabilities. id's maps ship complete ones.
   - Removing it loses bots on maps with incomplete `.aas` files.

## Plan

The phases are ordered by dependency. Each ends with the full test suite
plus the gate. The unsafe percentages are estimates of how much of today's
unsafe would be left.

| Phase | Work | Effort | Unsafe left |
|---|---|---|---|
| **0. Fixes and test hygiene** | the Arc leak; bounds-checked QVM (pointer, length); crash exit status; overbright via a Vulkan gamma pass; `Q3H_REQUIRE_PAKS=1` in fulltest; q3ref* out of `default-members`; the ui lockstep fails when its "unmatched" list grows | S–M | 100% |
| **1. Delete** | everything in the table above that needs no decision; strip `#[no_mangle]` where nothing imports the symbol (brings back the dead-code lint and finds more); modules export only `vmMain`/`dllEntry` | S–M | ~93% |
| **2. One crate graph** | a frozen `q3types` ABI crate (no build-time bindgen); Rust paths for every downward call (the 9 drifted signatures surface); upward calls through a `Host`/`Platform` interface passed to `Com_Init`, which removes `Q3_DEDICATED_BUILD`, q3null's symbol shadowing and the C test stubs; the botlib boundary as a Rust trait; one oracle tree builder | M | ~88% |
| **3. Refactor-proof tests** | state comparison off by default (behaviour on); golden outputs recorded once from the C for pure functions and loaders, giving a quick lane with no C and no paks; layout tests only for real ABI structs (~25 for modules); golden frames and draw-stream equality for the renderer; syscall-only lockstep for modules; a QVM participant in the cgame lockstep | M | ~88% |
| **4. Boundaries** | variadics as call-side macros over `snprintf` (removes 52 of 53 naked-asm entries); the VM as a Rust struct with slice access; msg/huffman on slices; typed, bounds-checked syscall decoding; a safe `trap_*` layer in modules (or decision 1's Rust interface); the qgl seam replaced by a `Gl` trait | M | ~70% |
| **5. Ownership** | per-subsystem state instead of `static mut`, crate by crate. Cvars as handles first, since they cross every crate. Then: server `Vec` clients and netchan `VecDeque`; the renderer as a `Renderer` struct building q3vk's `DrawState` directly (frames bit-identical, so PSNR stays exactly 51.437); AAS as owned slices; an entity arena; menus as enums; the JPEG decoder (decision 3) | L–XL | ~25% |
| **6. Errors** | `Result<_, ComError>` from the leaves up (interpreter, msg, fs, cm, client, server), with `ERR_FATAL` staying `-> !`; the longjmp confined to the native-module call, or gone with decision 1 | XL | ~5% (Vulkan, SDL, libc and the QVM image) |

How to run it, given "runnable first, perfect is the enemy of good":
- **Phases 0–2 are cheap and pay off everywhere.** They make the compiler
  check the cross-crate calls, give back the dead-code lint, and fix the
  memory bugs.
- **Phase 3 is the toll for everything after it.** Without it, every deep
  change fights the oracle tests.
- **Phases 4–6 don't have to be done everywhere.** Doing them in the crates
  you want to change next (the renderer, cgame, the server) gets most of
  the benefit without a whole-codebase rewrite.

One measured hazard: the QVM interpreter's speed depends on code layout.
5fb61cf aligns every loop to 64 bytes for that reason. Rerun the GPU
timedemo after any change to `vm_interpreted.rs`.
