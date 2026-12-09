# Audit 1: qcommon, q3shared, q3headers, q3client, q3server, xtask, and the workspace build

Scope: rust/qcommon (17,501 lines in src/, 9,600 in tests/), rust/q3shared (2,118),
rust/q3headers (194), rust/q3client (48), rust/q3server (60), rust/xtask (162), and the
workspace's build structure: rust/Cargo.toml, rust/.cargo/config.toml, all 20 build.rs,
the four gen-types generators, and how the engine crates link to each other.

Method: read the files, grep and small Python scripts over `git ls-files` (shipped crates =
everything except q3ref*, tests/ and gen-types/), `cargo metadata --no-deps`, and `nm -D`
on the existing release artifacts in rust/target/release. No build or test was run.
"Checked" means I measured or read it. "Inferred" means I estimated it.

---

## 0. Headline numbers (checked)

| What | Number |
| --- | --- |
| Struct/union names defined in more than one file (shipped sources plus the build-time bindgen outputs of qcommon, q3platform and q3sdl) | **160 of 457 names, 499 definitions, so 339 are redundant**. Histogram: 73 names ×2, 30 ×3, 26 ×4, 27 ×5, 4 ×6 |
| Copies of playerState_t / entityState_t / usercmd_t / trace_t / vmCvar_t | 5 each in shipped code: qcommon `sys.rs` (bindgen at build time), qcommon `struct_sizes_sys.rs` (bindgen at build time, used only for size asserts), q3cl/src/types.rs, q3renderer/src/types.rs (both bindgen output, frozen and checked in), q3bg/q_shared_h.rs (frozen bindgen, `#[path]`-included into 6 cdylibs). There are 2 more in the test-only q3ref-{game,cgame}/tests/lockstep/fields.rs, plus q3shared's own `CPlane` |
| cvar_s, netadr_t, glconfig_t, cplane_s | 6 copies each |
| Generated or frozen type files | q3renderer types.rs 8,028 + protos.rs 4,368; q3cl types.rs 6,279; q3botlib types.rs 4,906; q3sv types.rs 2,312; q3bg q_shared_h.rs 818; plus 3 build-time bindgen runs (qcommon ×2, q3platform, q3sdl) |
| Use of the generated files | q3cl types.rs: 31 of its 113 structs and 492 of its 1,274 consts are named in q3cl sources. q3renderer protos.rs: 392 of its 1,109 extern declarations are referenced |
| Cross-crate calls that go through the linker (an `extern "C"` declaration in one crate, resolved to a `#[no_mangle]` definition in another) | 1,209 declarations: 822 in q3renderer's protos.rs, 159 q3cl, 31 q3sdl, 29 q3platform, 13 qcommon, 9 q3sv. The compiler checks none of them against the definition |
| Declaration/definition signature drift | 9 pairs with a different return type, all ABI-compatible today: `qboolean` as u32 against i32 (CL_GameCommand, SV_GameCommand, UI_GameCommand, Cvar_Command), `!` against `()`, `*mut c_void` against `*mut botlib_export_t`. No arity mismatch found |
| qcommon's upward dependencies on crates it does not depend on in Cargo (it calls them by symbol) | 55 symbols: 21 `Sys_*` (q3platform), 21 `CL_*`/`S_*`/`UI_*`/`Key_*`/`cl_shownet` (q3cl or q3null), 7 `SV_*`/`BotDrawDebugPolygons` (q3sv), 4 client stubs (q3cl or q3server), 2 statics (`Q3_DEDICATED_BUILD`, `cl_cdkey`) |
| qcommon calling q3shared through `extern "C"` although it already depends on the crate | 17 functions (cm/mod.rs:86-104, engine.rs:12-41) |
| Unsafe indicators, qcommon | 187 `static mut`, 552 `unsafe fn`, 409 `extern "C" fn`, 452 `#[no_mangle]`, 1,521 `*mut`/`*const`, 1,564 raw derefs `(*x).`, 457 `.add/.offset`, 654 `c!(..)`, 242 libc str/mem calls, 84 libc FILE calls, 12 `from_raw_parts`, 88 `addr_of(_mut)!`, 0 transmute. At least 68% of non-comment code lines are inside `unsafe fn` bodies (a lower bound: multi-line signatures were not counted) |
| Unsafe indicators, q3shared | 25 `static mut`, 87 `unsafe fn`, 110 `#[no_mangle]`, 276 raw-pointer types; at least 66% of code in `unsafe fn` |
| Naked asm (x86-64 SysV only) | q3shared/src/variadic.rs (C variadic *definitions*, 53 uses across shipped crates) and qcommon/src/abortframe.rs (setjmp/longjmp) |
| Com_Error raise sites in shipped crates | 71 `ERR_FATAL`, 134 recoverable (`ERR_DROP` 130, `ERR_DISCONNECT` 1, `ERR_SERVERDISCONNECT` 2, `ERR_NEED_CD` 1) written as `Com_Error(ERR_x`, plus about 65 `ERR_DROP` through the renderer's `ri.Error`, plus every module `trap_Error` |
| Unreferenced `#[no_mangle]` items (no reference outside their definition in any shipped crate; tests excluded) | qcommon 43 items, about 510 lines. q3shared 27 items (colour tables, `_VectorMA` and friends, byte-swap no-ops, Parse3DMatrix…) |
| Dynamic exports of the game modules | libq3game.so 1,084, libq3cgame.so 546, libq3ui.so 477 exported symbols. Only `dllEntry` and `vmMain` are needed. quake3 exports 0 |

---

## 1. Workspace build structure and linkage

### A. Necessary complexity
- The oracles (q3ref*) need id's C plus `upstream-patches/` at test time (degree of freedom 6). q3headers is the right single place to produce that tree.
- Game modules as cdylibs with `vmMain`/`dllEntry` (q3game/q3cgame/q3ui and their -mp twins) are necessary only while native modules keep id's C ABI (see the open question in §2).
- Building q3game and q3game-mp (and the cgame/ui pairs) as separate crates is necessary because cfg(missionpack) changes bg_public.h. I checked: bg_public.h is the only engine/ABI header under `upstream/code` with `MISSIONPACK`. q_shared.h, g_public.h, cg_public.h, tr_types.h, ui_public.h, botlib.h, be_*.h and qfiles.h do not vary.

### B. Unnecessary complexity
1. **Five-plus copies of every shared struct** (table above). The q3sv generator already shows the fix: q3sv/gen-types/src/main.rs:7-10 blocklists the engine's types and re-exports `qcommon::sys::*` (q3sv/src/types.rs header). The other generators (q3cl, q3renderer, q3botlib) do not, so q3cl has its own `msg_t`, `netchan_t`, `cvar_t`, `vm_s` and the full botlib API (q3cl/src/types.rs:2146, 2217). q3renderer carries playerState_t, usercmd_t, netadr_t and msg_t, none of which a renderer needs. q3platform's build.rs re-bindgens `sysEvent_t|netadr_t|msg_t|field_t|cvar_t` (q3platform/build.rs:26) because it does not depend on qcommon. q3null hand-writes a sixth `netadr_t` (q3null/src/null_client.rs).
2. **Build-time bindgen in shipped crates on headers that will never change.** qcommon/build.rs (2 runs), q3platform/build.rs and q3sdl/build.rs run bindgen on every clean build. A *shipping* build therefore needs libclang, GNU `patch`, and id's C source in the `upstream/` submodule (q3headers/src/lib.rs:26-41 panics without it). upstream is id's final release and the header patches are fixed, so this is cost with no benefit. It also hurts the cross-platform goal (degree of freedom 5): libclang, the patch binary and `date` all have to exist on the build host.
3. **Linking by symbol instead of by Rust path.** Engine crates call each other through hand-written `extern "C"` blocks: q3cl/src/shared.rs:35-160 declares 159 qcommon functions and globals although q3cl depends on qcommon. q3renderer's generated protos.rs has 1,109 declarations; 717 are never referenced, and 243 of them point at q3renderer's *own* modules. There are three reasons, and only the first still holds:
   - **Cycles.** In C, qcommon calls up into CL_/SV_/Sys_ and they call down. Cargo forbids dependency cycles, so the upward edges (55 symbols, listed above) are resolved by the final link in q3client/q3server. That is also why q3client/src/lib.rs and q3server/src/lib.rs `pub use` every crate (without a Rust reference rustc would not link them), why q3server/src/lib.rs:43-55 defines four empty client stubs, and why `Q3_DEDICATED_BUILD` is a `#[no_mangle] static` that qcommon reads by symbol (21 uses).
   - **Gone: C still linking against the ports.** The doc comments still say so: qcommon/src/lib.rs:3, engine.rs:1, q3client/src/lib.rs:2, q3server/src/lib.rs:2, cm/mod.rs:11 ("q_math.c functions … are still C"). None of that C exists any more.
   - **Habit.** Downward calls (q3cl→qcommon, qcommon→q3shared) could be Rust paths today with no cycle.
   Cost of keeping it: no type checking across crates (9 drifted signatures already), more `unsafe` (every call to an extern is unsafe), and duplicated declarations.
4. **Copy-and-patch logic duplicated in all 10 oracle build scripts.** Each q3ref*/build.rs has its own `oracle()` that copies upstream files and runs `patch`: about 600 lines in total (q3ref/build.rs:48-100 is typical). q3headers::tree (q3headers/src/lib.rs:73-118) already does exactly this. The only difference: the oracles also apply their own subdirectory of patches.
5. **gen-types is four separate cargo projects.** q3{botlib,cl,renderer,sv}/gen-types each have their own Cargo.toml, Cargo.lock (212 lines each), gen.sh and main.rs (33–96 lines), and their own bindgen build. q3renderer's builds into its source directory (gen.sh:16 `$here/target`), unlike q3sv's (`build/`). PORT-REPORT.md:100 says three of the four were never re-run after code/ moved, so their outputs are not known to be reproducible.
6. **Three build-date implementations.** qcommon/build.rs:5-14 and q3platform/build.rs:5-17 shell out to `date` and ignore SOURCE_DATE_EPOCH. Neither has `rerun-if-env-changed`, so the date is whatever the last rerun saw. q3game/build.rs:19-36 computes the date in Rust and honours SOURCE_DATE_EPOCH. One shared helper would make builds reproducible.
7. **Game modules export their whole C namespace** (1,084 symbols for qagame). Every `#[no_mangle]` in q3game, q3bg (via `#[path]`) and q3shared becomes a dynamic export. This is harmless with RTLD_LOCAL (q3platform/src/unix_main.rs:594), but it is ABI surface nobody needs.
8. **xtask's C flags are vestigial.** xtask/src/main.rs:23-28 and 128-138 pass `CFLAGS_x86_64_unknown_linux_gnu` with `-fsanitize=address,undefined` and link libubsan "for the C the modules still compile". `cargo metadata` shows no shipped crate with a `cc` build-dependency. PORTING.md ("A module crate that still has C compiles it in its build.rs with cc") is stale too.
9. **The `-align-loops=64` workaround** (.cargo/config.toml) applies to every crate, build scripts included, to stabilise one function's placement (vm_interpreted's dispatch loop). It works, and an `[target.x86_64-…]` table does not block other targets. It is fragile, though: an environment RUSTFLAGS silently drops it, as the ASan build already does. A note in §2-D covers a structural fix.

### C. Removable without losing a degree of freedom
| Candidate | Where | Size | Why nothing is lost |
| --- | --- | --- | --- |
| Build-time bindgen in qcommon, q3platform, q3sdl | qcommon/build.rs:16-51, q3platform/build.rs:19-34, q3sdl/build.rs; qcommon/src/sys.rs, sys.h, struct_sizes.h | about 110 build lines, plus the `bindgen` and `q3headers` build-deps of 3 shipped crates | Freeze the output into a checked-in shared types crate (D1), as q3bg and q3sv already did. Layout tests travel with it. The oracles keep checking against the C |
| q3renderer/src/protos.rs unused declarations | q3renderer/src/protos.rs | 717 of 1,109 declarations, about 2,800 lines | Never referenced. Same-crate ones become `crate::` paths |
| q3cl/q3renderer types.rs entries that duplicate engine types | q3cl/src/types.rs, q3renderer/src/types.rs | about 94 + 99 duplicated structs, roughly 4–6k lines (inferred from struct counts × average size) | Re-export from the shared crate, as q3sv already does |
| `qcommon::engine` | qcommon/src/engine.rs | 59 lines. It redeclares q3shared::libc, a second `c!` macro, a second `c_ftoi`, and the ERR_ consts | Everything in it exists as a Rust item in qcommon::common/cmd or q3shared |
| Duplicate `c_ftoi` | qcommon/src/engine.rs:53, qcommon/src/msg.rs:56, q3jpeg/src/lib.rs (q3shared/src/lib.rs:28 is the original) | about 25 lines | Identical bodies |
| Oracle copy-and-patch code | 10 × q3ref*/build.rs | about 550 lines | Replace with `q3headers::tree` plus a patch-directory filter |
| Four gen-types projects | q3*/gen-types | about 1,380 lines including lockfiles | After D1 there is one types crate. Regeneration, if ever needed, becomes one `cargo xtask gen-types` |
| xtask C sanitizer flags and `-lubsan` | xtask/src/main.rs:128-138 | about 12 lines | No C is compiled into the shipped game |
| q3server client stubs, q3null's duplicated CL_ symbols | q3server/src/lib.rs:43-55, q3null/src/null_client.rs | about 120 lines | With a host-interface struct (D3) the dedicated server passes "no client" |

### D. Idiomatic rewrites
- **D1. One ABI types crate (`q3types`; checked that it is feasible).** It holds q_shared.h, qfiles.h, g_public.h, cg_public.h, ui_public.h, tr_types.h, botlib.h/be_*.h and the engine-internal qcommon.h structs, frozen from bindgen once. The size asserts move from qcommon/src/struct_sizes.rs onto these types. Today they assert sizes of *bindgen's view of the upstream headers* (qcommon/src/struct_sizes.rs:10-21), not of the Rust structs the code actually uses, so a drifted copy in q3cl or q3bg would not be caught by them. Every crate depends on it: it is a leaf, so no cycles. bg_public.h's missionpack variant stays where it is (q3bg). This is mechanical: one type crate plus import changes. The types keep their layout, so the differential tests keep working.
- **D2. Downward calls become Rust paths.** Delete q3cl/src/shared.rs's extern block in favour of `use qcommon::...` (q3sv already does this: q3sv uses 13 `qcommon::cm`, 9 `qcommon::common`, … paths). Do the same for qcommon→q3shared (cm/mod.rs:86-104) and for renderer self-calls. Mechanical once D1 lands (the types must be the same Rust types).
- **D3. Upward calls become an interface, not link-time resolution.** Gather the 55 upward symbols into two tables: a `Platform` table (Sys_*) and a `Host` table (client and server hooks: CL_Frame, SV_Frame, CL_PacketEvent, …). Each binary hands them to `Com_Init`, as the C's renderer already does with refimport_t. Plain Rust traits or a struct of `fn` pointers both work. This removes `Q3_DEDICATED_BUILD`, q3null's symbol shadowing, the q3server stubs and the `pub use` forcing in q3client/q3server, and it lets qcommon be built and tested without the oracle's C stubs (q3ref/src/shim_rust.c supplies them today). Effort M.
- **D4. Module exports.** Once modules no longer need C names internally, drop `#[no_mangle]` from everything except `vmMain`/`dllEntry`, or add a linker version script. That reduces the exports to 2.

### F. Test coupling (workspace)
- The bindgen `layout_tests(true)` blocks in generated types.rs (1,117 asserts in q3cl, 1,424 in q3renderer, 935 in q3botlib, 334 in q3sv) move to the shared crate with D1. They pin layout against what clang computed, which is exactly what must stay fixed for the QVM ABI.
- qcommon's tests link against q3ref's `shim_rust.c` (q3ref/build.rs:216-224) for the upward C symbols. D3 would let them pass a Rust test host instead.
- q3ref-game and q3ref-cgame lockstep `fields.rs` keep their own copies of the structs. That is fine (test-only), but they could compare against the shared crate's types.

---

## 2. qcommon (common, cmd, cvar, files, msg, huffman, net_chan, cm_*, vm, vm_interpreted, unzip/inflate, md4)

### A. Necessary complexity (brief)
- **Protocol 68 bit layout:** msg.rs's netField tables (msg.rs:649-780: field order, bit widths, the delta rules, the quirks listed at msg.rs:7-10), the adaptive Huffman coder's exact output (huffman.rs), netchan fragmenting and sequencing (net_chan.rs), and Com_BlockChecksum/MD4 (md4.rs), which pure checksums need. They must stay bit-exact. Their *representation* (pointer trees, msg_t with raw `data`) is free.
- **id's data:** BSP loading and collision (cm/*). Its float operation order is pinned for degree of freedom 4, because the QVM's pmove calls CM traces through syscalls and prediction must agree. The pk3 format and pure checksums (files.rs, unzip.rs central-directory reading) are pinned. The cvar and command semantics and their console text are pinned.
- **QVM:** the bytecode format (vmHeader_t, opcodes), the 32-bit data image addressed with a mask, the 13-int vmMain call, negative call targets as syscalls, args as 32-bit words on the VM stack, pointers as image offsets (VM_ArgPtr), floats bit-cast, `vmCvar_t` handles as indices into the cvar table, `fileHandle_t` as ints, and every struct passed through a syscall (struct_sizes.rs:22-111 lists them) with its 32-bit layout.
- **The interpreter's bounds checks and segment analysis** (vm_interpreted.rs:44-62, 296-400). They are the port's own defined behaviour for hostile QVMs and its performance work, and they are sound.

### B. Unnecessary complexity
1. **C ABI on everything.** 452 `#[no_mangle]` and 409 `extern "C"` in a crate that no C calls any more. Inside qcommon, modules reach each other three ways: `crate::common::Com_Error` (which is itself an `extern "C"` declaration of the naked-asm entry, common.rs:469-473), `crate::engine::Com_Error` (another declaration), and private `extern "C"` blocks (msg.rs:34-38, vm_interpreted.rs:74-78, inflate.rs:32, unzip.rs:58, net_chan.rs:75, files.rs:91, cmd.rs:32). That makes 10 same-crate extern declarations, each an unchecked signature.
2. **Shims kept only for tests to call by C name.** For example, `CM_TraceThroughTree` (cm/trace.rs:832-842) is a `#[no_mangle]` wrapper around `trace_through_tree`, called only by compare_cm. The same applies to CM_VectorDistanceSquared, CM_BoxBrushes, ChopWinding, WindingCenter, the MSG_*Float/Angle16/DeltaUsercmd family, unzLocateFile/unzeof/unzGetGlobalComment, and Z_FreeTags/Z_LogHeap. There are 43 such items, about 510 lines (list in §0); the engine uses none of them.
3. **Transitional scaffolding whose reason is gone.**
   - huffman.rs:4-9 says the pointer-linked tree exists because "msg.c, still C, keeps a huffman_t … Once msg.c is Rust too, this can become an index-based tree." msg.c *is* Rust now (msg.rs).
   - The inflate (inflate.rs:1-21) allocates zlib's internal state "in the zone through Z_Malloc as the C's zcalloc does".
   - unzip.rs:1-6 keeps `unz_s`/`unz_file_info` in C layout "because files.c copies and reads them". files.c is files.rs now.
   - qcommon's `sys.rs` bindgens `unz_s`, `z_stream`, `internal_state`, `file_in_zip_read_info_s`, `traceWork_t`, `clipMap_t`, `vm_t`. These are engine-internal; no module or wire format sees them.
4. **Dead or obsolete feature paths** (checked by grep; reachable only through cvars and commands that nothing sets by default):
   - No bytecode compiler on x64: `VMI_COMPILED` (vm.rs:480), `vm->compiled` (always 0), `VM_SymbolForCompiledPointer` (vm.rs:172, about 25 lines), `VM_LogSyscalls` (vm.rs:699, about 20 lines, "while debugging the vm compiler"), `VM_VM2C` (vm.rs:90).
   - CD-era code: `fs_cdpath` and `Sys_DefaultCDPath` (files.rs:214, 521); `ERR_NEED_CD`/`CL_CDDialog` (common.rs:439-449); `Com_TouchMemory` (common.rs:1319, cache warming for 1999 PCs); `Hunk_Trash` (empty, common.rs:1649); `Sys_BeginStreamedFile`/`Sys_StreamedRead`/`Sys_StreamSeek` (SMP-era streamed reads).
   - IPX: `NA_IPX`/`NA_BROADCAST_IPX` (net_chan.rs:68-69; 20 lines across the workspace).
   - Journaling (`com_journal`, common.rs:1667-1732, plus hooks in files.rs): a debug replay tool.
5. **C-isms with no reason left:**
   - Fixed-size global arrays that no format fixes: `cvar_indexes[1024]` (cvar.rs:47; QVMs hold indices, so the *handles* must stay stable, but a `Vec` with stable indices would do), `fsh[65]` (files.rs:227), `vmTable[3]` (vm.rs:80), `fs_serverPaks[4096]`, the `ospath[2]` toggle buffers (files.rs:373), the `info_*` static result buffers (files.rs:1910-1917, cvar.rs:530-531), `CMD_ARGV`/`CMD_TOKENIZED` (cmd.rs:70-78).
   - Intrusive linked lists through raw pointers: `cvar_vars` plus a 256-bucket hash (cvar.rs:41-51), `CMD_FUNCTIONS` (cmd.rs:76), `fs_searchpaths` (files.rs:218), the VM symbol list (vm.rs:221-283).
   - Out-params and C strings throughout: `FS_ReadFile(path, *mut *mut c_void) -> len`; `Cvar_VariableStringBuffer(name, buf, size)`.
   - `qsort` with a C comparator (vm.rs:68, 655).
   - `c!("..")` (654 uses in qcommon) where stable `c".."` literals exist. Other crates already use 2,447 of them.
   - libc FILE* I/O (84 calls in files.rs and unzip.rs) where `std::fs::File` would do.
6. **`Prepared` cache keyed by vm address** (vm_interpreted.rs:296-400). A global `Mutex<Vec<Arc<Prepared>>>` keyed by `(vm as usize, codeBase, …)` exists only because `vm_t` is a bindgen'd C struct that cannot hold a Rust field. It also contains a small bug (see E, "Found").

### C. Removable without losing a degree of freedom
| Candidate | Where | Lines | Why nothing is lost |
| --- | --- | --- | --- |
| 43 unreferenced `#[no_mangle]` items | §0 list (cm/polylib.rs, cm/trace.rs, cm/test.rs, msg.rs, unzip.rs, vm.rs, common.rs, files.rs) | about 510 | The engine and modules never call them. The tests that call them (compare_cm, compare_msg, compare_unzip, compare_common) would call the inner functions or drop the case. CM_TraceThroughTree is the public trace's own recursion and stays covered by CM_BoxTrace |
| Compiled-VM leftovers | vm.rs:90, 172-197, 480, 699-715; `compiled` field | about 60 | x64 never compiles QVMs (vm.rs:4-5) |
| inflate.rs (zlib 1.1.3 port), replaced by `miniz_oxide` (already a dev-dep) | inflate.rs | 1,540, replaced by about 40 lines of glue | Deflate decoding is deterministic on valid streams. The pure checksums come from central-directory CRCs, which unzip.rs keeps. The only change is which corrupt-stream error you get (compare_unzip's 400 mutated and 4,082 truncated cases would become "both fail", not byte-equal) |
| unzip.rs's C layout (`unz_s`, the bindgen'd zip structs, FILE*) | unzip.rs | about 855, down to about 350 (inferred) | Only files.rs reads them. The pk3 *format* stays |
| Journaling | common.rs:1667-1732 plus the files.rs hooks | about 100 | A debug tool. No data, protocol or module depends on it |
| CD path, CD dialog, Com_TouchMemory, Hunk_Trash, streamed-file hooks | files.rs, common.rs, q3platform | about 120 | No CD install exists. The q3key reading and `cl_cdkey` stay because the client still sends the key in its getchallenge/authorize handshake with servers, even though id's authorize server is defunct (a trade-off; keep it) |
| IPX address types | net_chan.rs, q3platform/unix_net.rs, q3cl | about 20 | IPX is not part of protocol 68 over UDP |
| `engine.rs`, `msg_t.rs` | qcommon/src | 62 | Aliases and redeclarations |
| Test hooks in shipped code | cmd.rs:82, cvar.rs:56, files.rs:2248, common.rs:2579-2604 | about 90 | Move behind `#[cfg(any(test, feature = "test-hooks"))]` |

### D. Idiomatic rewrites (target shape; cheap or deep)
1. **Com_Error: what it is today, and what a Result design needs.**
   - **Today (checked):** a hand-written setjmp/longjmp in naked x86-64 asm. `call_with_abortframe` saves rbx, rbp, r12-r15, rsp and the return address (abortframe.rs:42-71). `longjmp_abortframe` restores them (abortframe.rs:77-89). `Com_Init` and `Com_Frame` run their bodies under it (common.rs:2025-2030, 2275-2278). `com_error_v` (common.rs:393-456) does the side effects (CL_Disconnect, SV_Shutdown, CL_FlushMemory) *before* jumping.
   - **Frames it skips:** engine Rust, the QVM interpreter (vm_interpreted.rs), and native module frames (cdylibs, which reach it through `trap_Error` → syscall → `Com_Error`, q3cl/src/cl_cgame.rs:522-524).
   - **Not portable:** Windows x64 has different callee-saved registers (rdi, rsi, xmm6-15) and SEH, and aarch64 needs its own version. It blocks degree of freedom 5 unless it is rewritten per target.
   - **Ruled out: panic and catch_unwind.** The workspace is `panic = "abort"` (Cargo.toml), and unwinding through third-party C module frames would need `extern "C-unwind"` everywhere and is unsound for C compiled without unwind tables.
   - **What a Result design needs:**
     - (a) **ERR_FATAL needs no propagation.** It ends in `Sys_Error`, which exits, so it can stay a `-> !` function. That takes 71 of the 205 explicit sites off the table.
     - (b) **A `ComError` enum** {Drop(msg), Disconnect, ServerDisconnect(msg), NeedCd}. Its side effects move from the raise site to the single catch in `Com_Frame`. Nothing runs between the raise and the catch today, so moving them is behaviour-preserving.
     - (c) **`Result<_, ComError>` on every function that can reach a recoverable raise.** There are 134 explicit raise sites plus about 65 renderer `ri.Error(ERR_DROP)` and all syscall handlers. Their callers form most of the frame's call tree: Hunk_Alloc, FS_*, MSG_Write* overflow, CM_* loading, VM_Create and VM_Call, CL_ParseServerMessage, SV_* and the renderer loaders. This is the **deep** part: an XL, crate-by-crate conversion from the leaves up.
     - (d) **The interpreter is easy.** It is one loop: its `Com_Error(ERR_DROP)` checks (vm_interpreted.rs:439, 468, 477, 659, 703, 769-790, and the opStack checks in the run loop) become `return Err`, and a syscall handler's `Err` returns out of `VM_CallInterpreted`.
     - (e) **Native modules are the irreducible part.** While native modules use id's C ABI, an error raised inside a syscall must leave the module's C frames, which do not know about Result. **Keep a longjmp, but confine it to the module boundary:** wrap the native `entryPoint` call in vm.rs's `vm_call_v` (vm.rs:306-340) with its own abort frame and turn the jump into `Err` there. All engine code then becomes Result-based, and the longjmp only ever crosses module frames plus the one syscall handler. If native modules move to a Rust interface (open question below), the longjmp can go entirely.
2. **Variadics.** `variadic!` (q3shared/src/variadic.rs) exists because "the engine's C … calls Rust functions such as Com_Printf" (variadic.rs:3-6), and no C remains. Every caller of Com_Printf (593 calls), va (494), Com_sprintf (304), Com_Error (228) and Com_DPrintf (88) is Rust, and Rust can *call* libc's `snprintf` variadically on stable. So `com_printf!(c"fmt", args…)` can expand to `snprintf` into a buffer followed by a plain `com_print(&CStr)`. Console text stays byte-exact because the formatting is still glibc's. The only variadic that must be *defined* in Rust is `VM_DllSyscall`, because id's dllEntry ABI calls `syscall(int, ...)`. `VM_Call` (vm.rs:306-352) is called only from Rust (55 sites in q3cl and q3sv) and becomes `fn vm_call(vm: &mut Vm, cmd: i32, args: &[i32]) -> isize`. Mechanical, M (many call sites). It removes 52 of the 53 naked-asm entry points.
3. **VM.** `vm_t` (bindgen'd from vm_local.h) is engine-internal: modules never see it. Target: `struct Vm { name, kind: VmKind }`, with `enum VmKind { Native { lib, entry }, Interpreted { image: Box<[u8]>, mask, code: Prepared, symbols: Vec<Symbol>, program_stack, … } }`. The syscall handlers get `&mut Vm` instead of reading the `currentVM` global (vm.rs:72) through `VM_ArgPtr` (vm.rs:585-617). `Prepared` becomes a field: the global `PREPARED` Mutex and Arc cache disappears (about 60 lines, and the leak below). `Machine`'s raw `image`/`code` pointers become slices, since the indices are already masked or checked. Handlers decode args as `vm.arg_ptr::<T>(n)`, which returns a bounds-checked `&mut T` into the image (the QVM case is checkable; today it is `dataBase.wrapping_offset(x & mask)`, which can read past the image for multi-byte T). Effort M for vm.rs/vm_interpreted.rs; the handlers in q3cl and q3sv are another auditor's scope. Measure the interpreter timedemo after any change (the 6% alignment sensitivity).
4. **msg/huffman.** `msg_t` becomes a `Msg<'a> { data: &'a mut [u8], bit, readcount, … }`. Huffman becomes an index-based tree in a fixed `[Node; 768]` with `u16` links, as its own comment proposes. Delta encoding uses safe word access, since every netField is 4 bytes (msg.rs:783-790): read the struct as `[i32]` through `bytemuck`, or keep the one `unsafe` accessor. Cheap to medium. The bit-exactness tests (compare_msg, compare_c) are behavioural and survive.
5. **cvar and cmd.**
   - **Cvars:** `Cvars { vars: Vec<Cvar>, by_name: HashMap<CaseInsensitive, usize> }` with `CvarHandle(u32)`. vmCvar_t's `handle` is already an index, so the QVM ABI is unchanged. The 354 `static mut x: *mut cvar_t` globals across the workspace (qcommon 45, q3cl 65, q3sv 24, q3renderer 196, q3sdl 20) become handles or typed accessor structs. This is deep only because of its breadth across crates. Inside qcommon it is M.
   - **Commands:** `Vec<(name, fn)>` plus a tokenizer that returns `Vec<&[u8]>`.
6. **files.** `Vec<SearchPath>`, `enum SearchPath { Dir(PathBuf), Pak(Pak) }`, `std::fs::File`, a handle slab. The behavioural tests (compare_files compares paths, contents and printed text) mostly survive. L.
7. **cm.** Keep the float order (degree of freedom 4). Move from `clipMap_t` on the hunk with raw pointers to a `ClipMap { planes: Vec<Plane>, nodes: Vec<Node>, … }` with indices. Every allocation is today "the same Hunk_Alloc … in the same order, so the hunk is laid out as before" (cm/mod.rs:6-9). That constraint exists only for the field-by-field comparison in compare_cm (see F). L.

### E. unsafe in qcommon: classification and plan
Indicators are in §0. By cause (inferred from the indicator counts and from reading the files):

| Class | Share of qcommon's unsafe-context code (inferred) | What it is | How to remove or confine |
| --- | --- | --- | --- |
| (1) Irreducible FFI | about 5% | abortframe asm; `VM_DllSyscall` (id's module ABI); calling `dlopen`'d entry points; the module side of pointer-in-`isize` syscall args; QVM image access, though that one can be safe slices | One `module_abi` module (vm.rs's native branch) plus one `abortframe` |
| (2) Global mutable state | about 30% | 187 `static mut`: common 69, files 38, cm/patch 19, cm/load 14, cmd 12, cvar 8, vm 8, msg 7, net_chan 5 | Gather state into `Common { zone, hunk, cvars, cmds, fs, cm, vms, … }` owned by the main loop and passed `&mut`. Deep (L–XL) because of cross-crate users |
| (3) Raw pointers between engine structs | about 30% | `cvar_t*`, search-path lists, cmd list, `clipMap_t` arrays on the hunk, `vm_t*`, `msg_t*` params | Indices and handles (D3, D5–D7) |
| (4) Pointer arithmetic over buffers | about 20% | msg data, huffman, inflate (1,540 lines), unzip, cm lump loading (`.add/.offset` 457) | Slices; miniz_oxide; `bytemuck` for lump structs |
| (5) C strings | about 10%, overlapping the classes above | 654 `c!()`, 242 libc str/mem calls, `char*` out-buffers | `&CStr`/`&[u8]` in, `CString`/fixed `[u8; N]` out where the *size is part of the ABI*; Rust strings elsewhere |
| (6) Unions/transmute | about 0% | none | — |
| (7) Other | about 5% | libc FILE* I/O; `qsort`; `localtime` | std |

**Order and what is left (inferred):**
- **Step 1.** D1, D2, `engine.rs` and the dead items: types and paths only. About 95% of today's unsafe remains, but it gives type-checked cross-crate calls. S–M.
- **Step 2.** msg/huffman/inflate/unzip onto slices and miniz_oxide; VM into a Rust struct with slice access (D3). About 70% remains. M.
- **Step 3.** cvar/cmd/files/cm state into owned structs with handles (removes most of classes 2 and 3 inside qcommon). About 30% remains. L. It is gated by the other crates' cvar_t* globals.
- **Step 4.** C strings and FILE I/O. About 15% remains. M.
- **Step 5.** Result-based ComError with the longjmp confined to the module boundary. About 5% remains (class 1 only). XL.

**Found (bug, small): the interpreter leaks on ERR_DROP.** `VM_CallInterpreted` takes `let prepared = prepared(vm, false);`, an `Arc` clone (vm_interpreted.rs:531), and holds it across the whole run, including syscalls and its own `Com_Error(ERR_DROP)` checks. A longjmp out of the run skips the Arc's drop, so the refcount never falls. The next prepare removes the Vec's copy (vm_interpreted.rs:396), but the leaked count keeps the old `Prepared` alive forever: the code copy rounded up to a power of two, plus the jump table and `room`, about 1–3 MB for cgame.qvm. Each ERR_DROP raised while a QVM runs leaks one. PORTING.md's rule ("avoid owning heap values … across such calls") is broken here. Fix: a raw pointer into the Vec entry, or (D3) make `Prepared` a field of the VM.

**Also inferred, not a bug today:** `VM_ArgPtr` for native modules is `null.wrapping_offset(ptr)` (vm.rs:595, 613). That is a pointer without provenance under Rust's model. It works in practice, and it disappears with a Rust module interface.

### F. Test coupling (qcommon)
These tests compare internal state, not behaviour, and would have to change with the rewrites above:
- **compare_cm** (2,609 lines) compares the whole `clipMap_t` field by field: `ref_cm_state()` returns the C's `&cm` (q3ref/src/cm_ref.c:5, compare_cm.rs:175-184, 423), with "pointers compared as indexes". It also calls internal functions by C name (CM_TraceThroughSphere, CM_CheckFacetPlane, compare_cm.rs:2511-2600). It can move to the behavioural level: traces, contents, PVS, areas and entity strings over the shipped maps (it already does all of these as well). Drop the clipMap_t comparison when cm moves to Vecs.
- **compare_common** compares zone images byte for byte (compare_common.rs:224-259, 408-409), raw `netchan_t` bytes (866, 1027), and `vm_t` fields (1278-1299). Zone/hunk byte-equality pins the allocator design, so it must go if the allocators change; the observable behaviour (which allocation fails, Com_Meminfo text) can stay compared. Netchan can compare the packets sent and the messages delivered instead of the struct bytes.
- **compare_vm** compares `vm_t` fields and the translated `codeBase`/`instructionPointers` (compare_vm.rs:454-501). The return value, final image, syscall trace and printed text are behavioural and survive D3. The translated-code comparison does not.
- **compare_cvar/compare_cmd** use `reset_for_tests` and compare `cvar_list` text, which is mostly behavioural. Some cases read `cvar_indexes` order, which a Vec with stable indices preserves.
- **compare_unzip** compares inflate output on corrupt input byte for byte. With miniz_oxide it becomes "both reject", or "same bytes on valid input".
- **compare_msg and compare_c** (msg, huffman, md4) are behavioural (bytes on the wire). Low coupling. compare_c's `adaptive_coding` checks `size_of::<Huffman>() == ref_sizeof_huffman_t()` (compare_c.rs:36-37). That one assert goes with the index-based tree.
- **All qcommon tests** depend on q3ref's C stubs for the upward symbols (shim_rust.c). D3 replaces those with a Rust test host.

---

## 3. q3shared (q_shared.c, q_math.c, variadic, libc)

- **A.** q_math's float order (degree of freedom 4: pmove, AngleVectors, BoxOnPlaneSide, used by the QVM-parity native modules), the Info_* and COM_Parse semantics that id's data relies on, and `c_ftoi`/`c_dtoi`.
- **B.**
  - **Constants declared mutable.** 25 `static mut`, most of them constant data the C declared non-const: vec3_origin, axisDefault, the color tables, g_color_table, bytedirs (q_math.rs:39-80). Only `colorBlack[3]` is written (q3cgame cg_draw.rs and q3ui-mp ui_main.rs), and `vec3_origin`/`colorWhite` are taken as `addr_of_mut!` 20 times only to satisfy `*mut f32` signatures.
  - **27 unreferenced exports:** colour constants, `_VectorMA` etc., the byte-swap no-ops, Parse3DMatrix, COM_BeginParseSession.
  - **`variadic.rs`** is no longer needed except for VM_DllSyscall (D2 above).
- **C.** Make every table except colorBlack an immutable `static` (about 20 items; callers change `addr_of_mut!` to `.as_ptr() as *mut`, or better, take `&[f32; 3]`). Delete the 27 unreferenced items (about 150 lines). Once D2 lands, variadic.rs shrinks to one entry point (267 → about 80 lines).
- **D.**
  - **The `Vec3` functions.** They take `*mut f32` (`VectorNormalize(v: *mut f32)`) and would take `&mut [f32; 3]`. That is cheap and mechanical, but it fans out to every caller crate.
  - **Static buffers.** COM_Parse's static `com_token` (q_shared.rs:177) and va's rotating buffers (q_shared.rs:700) return pointers into statics, which is a reentrancy hazard. The target is a `Parser<'a>` over `&[u8]` returning `&[u8]` tokens, and `format!`-like macros writing into stack buffers. Deep because of the number of call sites: va 494 and COM_Parse used everywhere.
- **E.** Classes 2 (static buffers) and 5 (C strings) dominate. Nothing in q3shared is irreducible.
- **F.** compare_q_shared (29 tests) is behavioural (outputs and text), so it survives everything except signature changes to the call sites in the test.

---

## 4. q3headers, q3client, q3server, xtask

- **q3headers.** A good small crate. Once shipped crates stop running bindgen (D1), it becomes a dev/tool-only dependency and should also serve the 10 oracle build scripts (§1-C). Its `main.rs` belongs in xtask.
- **q3client / q3server.** The `#![no_main]` bin plus `#[no_mangle] main` in the rlib (q3client/src/main.rs, lib.rs:17-20) keeps C's runtime entry and SIGPIPE handling. That is fine, but it is the main reason the libraries can't have test harnesses (`test = false`). After D3 they become ordinary bins that build a `Host`/`Platform` and call `Com_Init`. The `cl_cdkey` statics and `Q3_DEDICATED_BUILD` (q3client/src/lib.rs:28-38, q3server/src/lib.rs:27-41) become fields of the host config.
- **xtask.** Fine. Remove the dead C flags (§1-B8). It is also the natural place for `gen-types` and `q3headers DIR` if they stay.

---

## Open question: id's C ABI for native modules, or a Rust interface (report, not a decision)

**Keeping id's C ABI for native .so modules** means keeping, in my crates:
- `VM_DllSyscall` as a Rust-defined C variadic (naked asm), plus the variadic machinery;
- vm.rs's 13-int `entryPoint` call;
- `VM_ArgPtr`'s pointer-from-integer path;
- the longjmp across module frames, since Com_Error raised in a syscall must leave C frames;
- `Sys_LoadDll`/`dlopen`.

It also keeps the per-module `trap_*` shims. These are other auditors' crates, but they number about 3 × 100–200 functions that pack pointers and floats into `isize`, plus `PASSFLOAT`.

**A Rust interface** (modules as rlibs linked into the engine, or a trait-object table) would let you delete:
- `VM_DllSyscall` and all of variadic.rs;
- vm.rs's native branch, `entryPoint`/`dllHandle`, and `Sys_LoadDll`/`Sys_UnloadDll`;
- the native `trap_*` packing layers. Native modules would call typed imports, and the switch in CL_CgameSystemCalls, SV_GameSystemCalls and CL_UISystemCalls would serve only the QVM;
- the module-boundary longjmp. A syscall error would come back as `Err` or a typed result, which makes the fully Result-based Com_Error of D1 possible end to end.

It would lose:
- third-party *native* mods (.so built against id's SDK);
- swapping a module without rebuilding the engine (Rust has no stable dylib ABI).

QVM mods (degree of freedom 3) are unaffected either way, and so is gameplay parity (degree of freedom 4).

---

## G. Top recommendations (ranked by payoff over effort)

| # | Recommendation | Effort | Risk |
| --- | --- | --- | --- |
| 1 | **One shared ABI types crate (`q3types`)**, frozen from bindgen, with the size and offset asserts moved onto it. Re-export it from qcommon::sys, q3cl, q3sv, q3renderer, q3botlib, q3platform, q3sdl, q3null and q3bg. Drop build-time bindgen from the shipped crates (qcommon, q3platform, q3sdl). This removes about 339 redundant struct definitions and the libclang/patch/upstream requirement of a shipping build, and it is the prerequisite for everything else | M | Low. Layouts are unchanged and the layout asserts move with them. Watch derive differences (Copy/Default) between the copies |
| 2 | **Rust paths for every downward call; delete unused and duplicate extern declarations.** That is q3cl/src/shared.rs's 159 declarations, 717 unused protos.rs entries, qcommon→q3shared, `engine.rs`, the duplicate `c_ftoi` and `c!`. The signatures become compiler-checked; the 9 drifted ones surface at once | S–M | Low |
| 3 | **Fix the Prepared Arc leak** (vm_interpreted.rs:531) and **delete dead code**: 43 + 27 unreferenced exports, the compiled-VM leftovers, IPX, CD path, journaling and Hunk_Trash. About 1,000 lines | S | Low. A few test cases call removed shims and would go with them |
| 4 | **Upward calls through a `Host`/`Platform` interface** handed to Com_Init (55 symbols). This deletes `Q3_DEDICATED_BUILD`, q3null's shadowing, the q3server stubs and the `pub use` forcing. qcommon then becomes testable without C stubs | M | Medium. The init order must stay as in the C (common.rs:2033 onward) |
| 5 | **Variadics as call-side macros over libc snprintf.** Keep only `VM_DllSyscall` (and only while the C module ABI is kept). `VM_Call` becomes `fn vm_call(&mut Vm, i32, &[i32])`. This removes 52 of the 53 naked-asm entry points, which is a precondition for other targets (degree of freedom 5) | M (about 1,700 call sites, mechanical) | Low. Text stays glibc-formatted |
| 6 | **Build hygiene.** Oracles use `q3headers::tree` (about 550 lines saved). Fold the four gen-types projects into `cargo xtask gen-types` or delete them after #1. Use one SOURCE_DATE_EPOCH-aware build date. Drop xtask's dead C flags. Export only `vmMain`/`dllEntry` from the modules | S–M | Low |
| 7 | **VM as a Rust struct** (`Vm` plus `VmKind`, slice-based image, `Prepared` as a field, handlers get `&mut Vm`). Also msg/huffman on slices and an index tree; inflate replaced by miniz_oxide. About 2,000 lines of pointer code go | M | Medium. Rerun the timedemo (interpreter placement sensitivity). Moves compare_vm, compare_unzip and compare_c's struct-level checks to behavioural ones |
| 8 | **Com_Error as `Result<_, ComError>`.** ERR_FATAL stays `-> !`. The longjmp is confined to the native-module call in `vm_call` (or removed if modules move to a Rust interface). Convert subsystem by subsystem from the leaves: interpreter, msg, fs, cm, then client and server | XL | High: behaviour on error paths. The differential tests already cover the error text, which helps. Do it after #4 and #7 |
