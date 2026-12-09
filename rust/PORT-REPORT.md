# Rust port report

## Final summary (2026-12-09, port/x64 at 208e2e0)

Quake III Arena 1.32 runs in Rust: the engine (quake3, q3ded) and every game
module (baseq3 and Team Arena cgame, qagame, ui), with SDL3 and Vulkan. No C
is built into the game; id's C stays only in `upstream/` (the submodule),
compiled by the test oracles (`rust/q3ref*`). `cargo xtask dist DIR` is the
build (CMake is gone).

### Milestones

| Tag | Commit | What |
| --- | --- | --- |
| `m1-runnable-rust` | 23008f4 (2026-12-08) | quake3 and q3ded link no C from code/: qcommon, platform, jpeg-6, botlib, client + sound, server, renderer front end in Rust; game modules still the shipped QVMs |
| `m2-no-c` | d17ec73 (2026-12-09) | q3_ui, missionpack ui, qagame (both), cgame (both) as native Rust modules; CMake deleted; harness on `cargo xtask dist` |
| (after M2) | 208e2e0 | code/ removed (headers from upstream/ + upstream-patches/, rust/q3headers); native cgame matches 1.32's cgame.qvm; bot AI lockstep coverage; all tests green in release (harness/fulltest.sh) |

Final checks: `gate.sh x64-vk` with `Q3H_NATIVE="ui cgame game"`: the engine
with the QVM cgame min 51.437 dB, the native Rust cgame min 50.961 dB, 0 of
630 four.dm_68 frames below 50 dB against the real 1.32 capture (ref-a);
maps, net (both directions) and download PASS (bf4c84f; 208e2e0 changes only
the server's gamestate buffer, which is zeroed now). ASan bot match, all three modules native:
PASS, 151 frags, no reports. Team Arena: maps 21/21, ASan CTF match PASS.
Frags, 10 min q3dm7, QVM game 163/146/139 vs native Rust qagame 149/147/133.
`harness/fulltest.sh` (cargo test --release --workspace): PASS, 455 tests,
0 failed, 535 s.

### C bugs found

The differential tests ran id's C beside each port; 121 Rust source files
have a "Found in the C" section naming what they found. The rows below list
them per step. The main kinds:
- **Out-of-bounds reads and writes on hostile or truncated input**: the
  Info_* string functions, COM_ParseExt, Netchan_Process, the BSP, image,
  shader and skin loaders, jpeg-6's data source and Huffman tables, the
  tty input line. The port stops at the bound.
- **Uninitialised reads**: Sys_GetPacket's address, bot goals and
  moveresults, teammates[] in the team orders. Also the unwritten last byte
  of a message ending on a byte boundary: MSG_WriteBits' cursize is
  (bit >> 3) + 1. That byte went out as stack garbage in CL_WritePacket,
  SV_SendClientSnapshot and SV_SendClientGameState, and it was the cause of
  compare_server's long-standing intermittent failure. The port zeroes all
  of these.
- **Use after free**: SV_ChangeMaxClients leaves netchan_end_queue in the
  freed client array.
- **Out-of-range entity**: SV_ClipMoveToEntities reads gentity -1 for
  botlib's pass entity -1.
- **ABI**: trap_BotMutateGoalFuzzyLogic passed a float to the variadic
  syscall without PASSFLOAT, and the port had copied it (fixed in both).
- **Non-terminating loops**: Q_log2 of a negative number, tty_FlushIn at EOF.
- **Native versus QVM**: in the QVM, cgame's rand() is bg_lib's
  module-private generator, q3lcc folds `SCREEN_HEIGHT * 0.30` to 143, and
  floats stay float. 367e248 makes the native cgame do the same.

### ub-patches (the C's undefined behaviour made to match the port's defined choice)

| Oracle | Patches |
| --- | --- |
| q3ref-game | 14: q_shared, g_team, g_syscalls (PASSFLOAT), ai_dmq3 ×4, ai_dmnet ×2, ai_chat, ai_team ×2, ai_cmd, ai_main |
| q3ref-cgame | 11: q_shared, cg_players ×2, cg_main, cg_localents, cg_consolecmds, cg_marks, cg_predict, cg_servercmds, cg_draw, 12-cgame-qvm (bg_lib rand, centre-print y, head in float) |
| q3ref-server | 3: sv_world (pass entity bound), sv_snapshot and sv_client (zeroed message buffers) |
| q3ref-ui | 2: q_shared, ui_main (UI_GetTeamColor) |
| q3ref-client | 1: cl_input (zeroed packet buffer) |

The fork's deliberate changes to id's C (64-bit fixes, the files.c download
fix, com_hunkMegs 128 and others) are `upstream-patches/`: 14 general, plus
botlib 8, cgame 2, client 4, mpui 1, platform 10, q3_ui 2, qagame 3,
renderer 9, server 2. The oracles and rust/q3headers apply them.

### Unsafe

The port is line by line: C's globals are `static mut`, its pointers are raw
pointers, and the exports are `#[no_mangle] extern "C"`. In the shipped
crates (not the oracles, not tests) there are about 254,000 lines of Rust
with 8,536 lines that contain `unsafe`. The most are in q3game (1,164),
q3sdl (1,064, mostly FFI), q3renderer (1,061) and q3botlib (1,014).
q3renderer (665) and q3sdl (719) hold most of the `static mut`. Safety comes
from equivalence with id's C, checked by the differential tests, lockstep
and the gates, and the sanitizers (ASan bot matches with the Rust
instrumented, b3ddc28). It does not come from the type system. Making it
idiomatic Rust is the next stage of work.

### Known follow-ups

- **Native cgame float precision.** The margin over the 50 dB bar is under
  1 dB, because cgame still computes in double outside the status-bar head.
  Full float emulation (about 300 sites, plus q_math shared with qagame's
  pmove) was declined. The recipe that reaches the QVM's own 51.44 dB is in
  the notes, native-qvm.md.
- **QVM differences the demo doesn't exercise**: acos (the QVM uses
  Q_acos), atof (bg_lib's float version) and bg_lib's `%f`.
- **Native qagame keeps libc rand.** The QVM uses bg_lib's LCG, seeded from
  the clock, so neither is reproducible; the frag matches show no
  difference.
- **Bot AI coverage is 72.9% (baseq3) and 73.5% (Team Arena).** Reached in
  neither test: BotChat_StartLevel (needs a real map change), shootable
  buttons, interbreeding, and long CTF orders (qagame-bots.md lists the
  rest).
- **Not rerun since code/ moved:** the gen-types generators, except
  q3sv's, whose output was unchanged. (gen-qgl.py is gone: 35fc1f4.)
- **GPU timedemo** (RX 6800 XT, RADV; the user's desktop, 2026-12-09):
  four.dm_68, 1260 frames, ~950 fps with the cgame and ui QVMs
  interpreted. id's C with OpenGL (radeonsi) does 977-993 fps on the same
  machine, so the Vulkan port is within about 4%. The first GPU runs of the
  final build gave ~895: commit 208e2e0 moved vm_interpreted's dispatch loop
  32 bytes, and that alone cost 6% on Zen 3. Since then every loop is
  64-byte aligned (rust/.cargo/config.toml), which brings both layouts to
  ~950. Found by GPU A/B runs bisecting from the 2026-12-08 builds (Xvfb
  and lavapipe can't see the difference).
- **Unmerged branches, from the 2026-12-08 qagame port:** `qagame-integ`
  and ten `worktree-agent-*`. Two of them, a64f688… and a72a568…, are in
  port/x64 patch for patch; the rest reached it by re-landing, not as
  ancestors. They were left in place, not deleted.

---

One row per step of `build/rust-port-brief.md`. Gate = `Q3H_NO_DESKTOP=1 harness/gate.sh x64-vk` (Xvfb, lavapipe, Khronos validation on for the demo); bot match = `harness/botmatch.sh x64-vk-asan NAME 5` (ASan/UBSan, q3dm7, 5 minutes). GPU timedemos are left to the user: `harness/timedemo.sh x64-vk` on the desktop.

| Step | Port, commit | Differential tests | Planted bugs caught/planted | four.dm_68 PSNR min / mean | Timedemo frames, fps (lavapipe) | Validation errors | Sanitizer reports | C bugs found | For the user |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 qcommon rest | common.c, net_chan.c, vm.c, fs_printf.c, q_struct_sizes.c (rust/qcommon), q_shared.c, q_math.c (rust/q3shared; game modules link it as q3modshared); commit 1a163ec | compare_q_shared: 29 tests, 128 to 3000 cases each plus directed sweeps (Q_rsqrt 32768 bit patterns, BoxOnPlaneSide 5400-case grid, COM_Parse edges 96 runs, 9 Com_Error child cases); compare_common: 12 tests (zone, hunk 300 each; filters, Info_Print, addresses, StringToAdr, ParseHex 2000 each; command line, netchan 300; Field completion 400; symbols 1000; VM_Create/Call/Restart on generated .qvm 120). Oracle: upstream q_shared.c/q_math.c renamed ref_*, upstream common.c/net_chan.c/vm.c renamed cref_* (patches 12, 13; patched copies byte-identical to the tree). q_struct_sizes.c: compile-time asserts (a wrong size fails the build, checked) | 30/31 (q_shared 6/6, q_math 6/7, common 7/7, net_chan 6/6, vm 5/5); the survivor (ClampChar bound 127 to 126) is equivalent | 51.437 / 71.274 | 1260, 260.9 | 0 | 0 (bot match 67 frags) | Q_log2 of a negative number loops forever; Info_RemoveKey strcpy on overlapping strings (corrupts with glibc); Info_SetValueForKey writes 1 byte past at the maximum length; COM_ParseExt terminates a 1024+ quoted token one byte past com_token; Com_Filter reads past its strings; Info_Print copies into fixed buffers unbounded; Netchan_Process copies up to 4 bytes past msg; NET_OutOfBandData copies unbounded; vm.c reads initialised data past a short .qvm. The port stops at each (module docs). Port bugs found by the new tests and fixed: hunk preference constants in the wrong order (h_high treated as h_dontcare), com_token one byte short; an earlier port's bug found too: vm_interpreted OP_ADDF/OP_MULF with two NaNs took the other NaN than the engine's -O2 C (the oracle's vm_interpreted.c is now built -O2) | GPU timedemo not run (no desktop). rust/q3ref-botlib, q3botlib, q3platform, q3sdl, q3null, q3ref-platform in the tree are later steps' work in progress (botlib = step 7, platform = step 2), not part of this commit |
| 2 platform | unix_main.c, unix_net.c, unix_shared.c, linux_common.c, linux_signals.c (rust/q3platform, main included), null_client.c, null_input.c, null_snddma.c (rust/q3null, q3ded), sdl_glimp.c, sdl_input.c, sdl_snd.c, linux_qgl.c (rust/q3sdl, sdl3-sys on the system SDL3 3.4.2; linux_qgl.rs generated by gen-qgl.py, since 35fc1f4 a hand-written table of the 64 functions q3vk implements); commit b2510ec | rust/q3ref-platform: upstream + upstream-patches/platform/01-10 (patched copies byte-identical; 04 and 06-10 were the fork's own SDL C, not id's, and 3cc0013 replaced q3sdl's comparisons with it by behavioural tests), exports ref_*/refnull_*; 51 tests (q3platform 32, q3null 2, q3sdl 17): address conversions and LAN ranges, StringToAdr, ListFiles on generated trees, tty line editing and history fed through a pipe, the event queue, SnapVector, the null stubs, the qgl table pointer for pointer, key translation, gamma, GLimp_Init on lavapipe under Xvfb | 78/79 (unix_main 13/13, unix_net 9/9, unix_shared 8/8, linux_common 4/4, linux_signals 5/5, null_* 12/12, sdl_input 9/10, sdl_glimp 7/7, sdl_snd 5/5, linux_qgl 6/6); the survivor is equivalent (`& 0x1f` vs `& 0x3f` on a 2-byte UTF-8 lead byte) | 51.437 / 71.274 | 1260, 261.8 | 0 | 0 (bot match 69 frags) | tty input past 255 characters overflows the line buffer (glibc's fortify aborts the C); Sys_ConsoleInput uses an uninitialised key at EOF; tab completion cleanup reads buffer[256]; Sys_Error/Sys_Warn vsprintf into 1024 bytes; Sys_GetPacket reads an uninitialised from when recvfrom fails; SE_PACKET copies uninitialised ipx[]; localIP[0] never filled; QGL_Init never assigns dllGetTexLevelParameterfv/iv; log wrappers call NULL dll pointers for GL functions q3vk lacks; logColor4ub passes unsigned bytes to dllColor4b; S_IFDIR test also matches sockets and block devices; tty_FlushIn loops forever at EOF; gl.log never closed. The port stops at each | GPU timedemo not run (no desktop). Q3_SDL_BUNDLED=ON (no system SDL3) is untried: sdl3-sys would need SDL3_LIB_DIR or its build-from-source feature |
| 5 jpeg-6 | rust/q3jpeg (all 36 compiled files) + rust/q3ref-jpeg; commit 76a5e0f | 11 differential tests: 1132/1132 shipped JPEGs byte-identical through LoadJPG, 840 option decodes, SaveJPG at every quality, 400-case encoder proptest, transcode, 400 mutated + 4082 truncated/corrupt inputs, 329 struct fields. Crate check (all 1132 JPEGs in baseq3 pak0-8 + missionpack pak0-3): jpeg-decoder 0.3 5 exact, 21.7% of pixels differ (max 3); zune-jpeg 0.4 5 exact, 35.3% differ (max 93), so jpeg-6 was ported | 15/18, 3 survivors equivalent (before plan v2) | 51.437 / 71.274 | 1260, 234.4 | 0 | 0 (ASan bot match, 150 frags) | jdatasrc reads up to 4 KB past the buffer; jdhuff over-subscribed DHT writes out of bounds, huffval index, DC symbol > 15; jdcoefct SOS component order; jcparam add_huff_table reads 256 bytes, jpeg_add_quant_table unchecked; tr_image.c: LoadJPG alpha loop overruns for grayscale, SaveJPG empty_output_buffer overrun, static hackSize | none |
| 6–8 botlib, client + sound, server | code/botlib (rust/q3botlib + rust/q3ref-botlib), code/client (rust/q3cl + rust/q3ref-client, upstream-patches/client 01–04), code/server (rust/q3sv + rust/q3ref-server, upstream-patches/server 01–02), linked into quake3 (q3client) and q3ded (q3server; q3ded now has no C from code/); commit c4eabac | q3botlib 21 tests (AAS/routing/movement/goals/chat/weights/world on shipped maps vs the C); q3cl 95 tests (netchan, parse, input, keys, console, cinematics, cgame/ui syscalls, sound mix/DMA/ADPCM/wav); q3sv 9 tests (layout 182, world 160 generated + 4 maps × 6, netchan 300, small 300, bot imports 40, whole-server scenarios 61 generated + 20 on shipped maps comparing packets, buffers, globals and text after every step, 1 pinned regression); q3sv region coverage 70% → 81% | botlib 31/31; client 8/10 (2 equivalent); server 3/10 (2 equivalent, 4 since given inputs, not re-run under plan v2; 1 gap: client acking exactly 29 frames back) | 51.437 / 71.274 | 1260, 222.9 | 0 | 0 (ASan bot match on c4eabac, 163 frags) | SV_ChangeMaxClients leaves netchan_end_queue pointing into the freed client array (next message queued behind unsent fragments is written to freed memory): the port re-points it and the test applies the same repair to the oracle after map changes; known C quirks kept (lastCluster, BOTLIB_EA_ACTION returning -1, extra DPrintf argument, sv_MaxRate name, uninitialised last packet byte); undefined cases stopped at the bound (module docs) | maps.sh 36/36, warnings identical to maps-ref (on the reserved ports, e611bd6); net both ways and download PASS. Open: scenario_shipped once differed in one byte of an unsent fragment buffer after a map change, not reproduced since. q3ref shim Sys_ListFiles allocates with the C Z_Malloc, qcommon's Rust Z_Free aborts on it (q3ui agent works around it). Kept for bindgen: code/botlib/aasfile.h, code/client/{client,keys,snd_local,snd_public}.h |
| 9 renderer front end — **M1** | code/renderer/tr_*.c (all 23) → rust/q3renderer + rust/q3ref-renderer (upstream + upstream-patches/renderer 01–09); wired a02e34f, C deleted in the M1 commit 23008f4 (code/jpeg-6 headers too; kept code/renderer/{qgl,tr_local,tr_public}.h for q3sdl's bindgen). quake3 and q3ded now link no C from code/ | compare_init, compare_maps (31 maps × 8 views with models, sprites, rails, beams, polys, dlights, portals, 2D, + cvar/GL variants), compare_api (184 models, skins, 1439 script shaders, remap, fonts, screenshots, proptest MarkFragments/LightForPoint/inPVS), compare_synth (MD4, fonts, every shader drawn 2D+3D in 4 configs), compare_flares, compare_misc (SMP, r_speeds, GL errors, scene limits); Rust == C bit for bit; line coverage 88.1% | not required (plan v2) | 51.437 / 71.274 | 1260, 143.1 in the gate (long lane, CPUWeight=idle: load noise, not a benchmark). Back to back in the quick lane: C renderer 211.7, Rust renderer ~211 (parity); thin/fat LTO no gain; a987436 (q3vk double-buffered frames, present at next swap) ~320 | 0 | 0 (ASan bot match on 23008f4, 161 frags) | skin surfaces allocated sizeof(pointer); loaders read past truncated files; BMP 16-bit, PCX bounds; >8 shader stages, tcMod strcat, uninitialised const rgbGen; BSP lumps past EOF, one-lightmap hack, stitch arrays one past end; light grid top layer read past the end; R_inPVS negative cluster; 32-dlight shift (module docs; port stops at the bound) | maps 36/36 identical to maps-ref, net both ways, download PASS. Remaining C in code/: game modules only (cgame, game, q3_ui, ui = M2). GPU timedemo for the user: `harness/timedemo.sh x64-vk` on the desktop |
| M2: q3_ui (baseq3 ui) | all 40 code/q3_ui files → rust/q3ui (cdylib → baseq3/uix86_64.so via CMake q3_rust_module) + rust/q3ref-ui; code/q3_ui deleted in a6725cc | q3ref-ui lockstep: the Rust and C modules side by side, every syscall and every global (DWARF-driven) compared after each call | not required | 51.437 / 71.274 (Q3H_NATIVE=ui) | 1260 | 0 | bot match PASS, 159 frags (native ui until the pure connect reloads ui.qvm, as 1.32 does) | see rust/q3ui module docs | harness: Q3H_NATIVE selects native modules for our builds |
| M2: qagame + missionpack ui | code/game g_*.c and ai_*.c → rust/q3game, q3game-mp (+ rust/q3bg) + rust/q3ref-game (ub-patches 01–11); code/ui → rust/q3ui-mp + rust/q3uishared; switched and deleted in d35ad28 (q3sv fix 6cfd20a) | qagame lockstep 12 cases (6 baseq3, 6 mp incl. CTF) plus bots in the lockstep since 98ccbc1 (every BOTLIB_* call compared); unit differential tests (ai_units, ai_dmq3/team units, bg, g_*); planted 102/113; mpui lockstep_mp 24 × 2500 vs -O0 gcov oracle, 77.8% lines | gate x64-vk Q3H_NATIVE="ui game" PASS (min 51.4 dB); ASan bot match q3dm7 native ui+qagame PASS, 116 frags, clean (after 6cfd20a: SV_ClipMoveToEntities read gentity -1) |
| M2: cgame (both) | code/cgame (all 20) → rust/q3cgame, q3cgame-mp + rust/q3ref-cgame (ub-patches to 11); code/cgame, code/ui C and bg_*.c deleted in b140d5f (93b92a0 wrapping clientinfo) | cgame lockstep 8+8 cases × 2000 frames; cg_draw gcov 95.4/93.9%; Rust cgame avidemo 630/630 identical to id's C cgame native | gate x64-vk all native PASS: engine+QVM cgame vs ref-a min 51.4 dB, native cgame vs ref-a-cnative 630/630 identical (native vs QVM differs for C and Rust alike: 595 frames < 50 dB; agent on it); ASan bot match all native PASS, 130 frags, clean |
| **M2** — no C outside upstream/ and the oracles | CMake deleted; `cargo xtask dist` (fc2131d, 6029ac1) is the build; q3modshared gone; harness tgacmp in Rust; commit d17ec73 | tgacmp.rs output equal to tgacmp.c on 5 pairs | gate cargo-vk all native PASS (51.4 dB / 630 identical, maps 36/36, net, download); ASan bot match cargo-vk-asan all native PASS, 139 frags, clean; Team Arena maps 21/21 all native |

**Sound and input check (step 2, Rust SDL layer, x64-vk on Xvfb, `+set s_initsound 1 +set in_mouse 1`):** SDL 3.4.2 picked the pipewire audio driver: 22050 Hz, 16 bits, 2 channels, 32768 samples, with no sound errors (only the usual 8-bit/non-22kHz wav warnings that 1.32 also prints). Keys sent with XTest to the focused window reached the console: `/echo keytestok` printed keytestok, and two `/viewpos` commands ran. Mouse button 1 ran its bind (`echo mouseoneok`). A 300-pixel mouse move turned the view from yaw 54 to 21. Script: /tmp/claude-1000/s/323229094418/scratchpad/sndin/run.sh (xdotool isn't installed; it calls libXtst through ctypes). Found while doing this: SDL3 had been opening every "Xvfb" harness window on the desktop Wayland compositor, because WAYLAND_DISPLAY was set (the C SDL layer did the same since the SDL3 switch; rendering stayed on lavapipe, so the PSNR numbers are unaffected). harness/common.sh now unsets WAYLAND_DISPLAY and sets SDL_VIDEO_DRIVER=x11 in Xvfb mode (commit 516b756). That made one change: the logs now say "video driver x11" instead of "wayland".

**Harness, commit 516b756:** heavy.sh runs two job slots (a = the old q3-heavy.lock, b = q3-heavy-b.lock with CARGO_TARGET_DIR=rust/target-b) in q3heavy.slice, capped at 14G total with no swap (raised to 18G in db3f404 at the user's direction, with oom_score_adj 1000 per job) (`systemctl --user set-property --runtime`), and still 8G per job. Game runs take q3-game.lock in q3h_client/q3h_server. Xvfb mode now forces SDL's x11 driver. The OOM containment was checked with scaled caps (job 2G, slice 3G, the test slice nested inside q3heavy.slice): the job over its cap was killed in its own scope, both slot jobs were killed inside the slice, and gnome-shell was untouched. I did not run full-size hogs (2×20G) because the per-job cap would stop each at 8G, so they would never test the slice.

**Bisect note:** d526e31 (harness: wt-new.sh and land.sh) accidentally included the staged deletion of the jpeg-6 C files while CMakeLists.txt still listed them, so the CMake build is broken at d526e31 and 4dd3d9f. Skip both when bisecting (`git bisect skip d526e31 4dd3d9f`). 76a5e0f repairs it. land.sh now refuses to land while the main checkout's index has staged changes.

**Sanitizer note (b3ddc28):** before b3ddc28 the Q3_SANITIZE build instrumented only C, so the ASan bot matches on c4eabac and 23008f4 (rows 6–8 and 9) checked the remaining C and libc interceptors, not the Rust port. From b3ddc28 the Rust is instrumented too (-Zsanitizer=address via RUSTC_BOOTSTRAP, debug assertions, overflow checks). First run: Q3H_NATIVE=ui bot match, sv_pure 0, PASS, 154 frags, no reports.

**Harness note (b3dabd5):** compare.sh exited 0 on a FAIL (tee), so gate.sh never failed on images before b3dabd5. Every earlier gate row above printed "result: PASS" in its compare step, so they stand.
