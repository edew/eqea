# Comparison harness

Checks that a build of this source behaves like id's Quake III Arena 1.32c
Linux binaries. Nothing here is game data: the scripts expect the 1.32c
binaries in `build/reference/game/` and the Steam paks (see `common.sh`).
Every run uses a fresh `fs_homepath` under `build/harness-out/`.

Builds: `ref` (1.32c, client in Steam Linux Runtime sniper) and any build of
this tree in `build/<name>/` (`cargo xtask dist <name>` in `rust/`), normally
`x64-vk` and `x64-vk-asan` (`--asan`). Our builds run on a basepath that holds only the paks,
so every build runs the shipped 1.32 QVMs, and always render with the Vulkan
backend: the harness turns Khronos validation on (lavapipe under Xvfb) and
fails on any validation error. Timedemos run with validation off.

The tree now builds only x64 with SDL3, Vulkan and the Rust ports. The
`i386`, `x64` (X11/GLX/OSS) and `x64-sdl` (SDL3 with OpenGL) builds in the
tables below are history: their code is in `upstream/` (id's C, the
submodule) and in this branch's history before the cleanup. The
differential tests' C reference is built from `upstream/code` plus
`upstream-patches/`, by each oracle crate's build.rs (`rust/q3ref*`, through
`q3headers::oracle`).

| Script | What it checks |
| --- | --- |
| `avidemo.sh BUILD RUN [FPS]` | Plays `four.dm_68` with `cl_avidemo 10`: 630 TGA frames at fixed 100 ms game-time steps. |
| `compare.sh REFRUN RUN [DB]` | Per-frame PSNR (ImageMagick's `compare -metric PSNR` formula, in `tgacmp.rs`) against the reference capture; every frame must be >= `threshold`. |
| `timedemo.sh BUILD RUN` | `timedemo 1`: must report 1260 frames. With `Q3H_DISPLAY=host`, timing on the GPU with `vblank_mode=0`. |
| `maps.sh BUILD RUN [REFRUN]` | `+map` for each of the 36 shipped maps; the client must enter the game, and the warning/error lines must equal the reference's. |
| `net.sh SERVER CLIENT RUN` | SERVER's `q3ded` with `sv_pure 1` on q3dm17 with a bot; CLIENT joins with `+connect localhost` and must enter the game. |
| `download.sh SERVER CLIENT RUN` | Auto-download (CVE-2006-2082): a pure server serves a mod pk3 of our own, which the client must download; traversal paths, non-pk3 files and id paks must be refused. |
| `gate.sh BUILD` | All of the above against the reference captures. |
| `fulltest.sh [NAME]` | `cargo test --release --workspace` in the long lane, with `Q3H_REQUIRE_PAKS=1` (a test that finds no paks fails instead of skipping); one line, `PASS\|FAIL commit passed failed secs [failing binaries]`, to `build/harness-out/fulltest[-NAME].txt`. After each integration and each batch of landings. |
| `botmatch.sh BUILD RUN [MIN] [MAP] [GAMETYPE]` | A pure server with five bots plays to the timelimit with a client connected; with `x64-asan`, any ASan/UBSan report fails it. Under `Q3H_GAME=missionpack`, a CTF or one-flag CTF team match (below). |

Timedemo fps from `gate.sh` or any `Q3H_LANE=long` job is not a benchmark: the long lane runs at `CPUWeight=idle`, so other jobs starve it. Measure fps in the quick lane, builds alternated back to back.

`Q3H_NATIVE="ui cgame game"` (any subset): our builds run those modules natively (`vm_X 0`): the Rust modules linked into quake3 and q3ded (no .so files), `baseq3`'s or, with `fs_game missionpack`, Team Arena's; the reference always runs the shipped QVMs. E.g. `Q3H_NATIVE=ui harness/gate.sh x64-vk`. A build from before the modules were linked in that has them as `build/BUILD/$Q3H_GAME/*x86_64.so` (`build/ref-cnative`) still gets them through a basepath of its own (`build/BUILD/harness-base`).

With `cgame` in Q3H_NATIVE, gate.sh compares the demo twice against `ref-a`: with the QVM cgame (the engine) and with the native one. A native cgame drew four.dm_68 differently from the QVM (595 of 630 frames below 50 dB, id's C as much as the port) until q3cgame emulated 1.32's cgame.qvm where the demo shows it (367e248: bg_lib's rand, the centre-print y q3lcc folded to 143, the status-bar head in float); the rest is still double, so the native capture's margin is under 1 dB (min 50.96). `Q3H_REF_CNATIVE=ref-a-cnative` compares against id's C cgame built as a native module instead: `build/ref-cnative` holds it (`baseq3/cgamex86_64.so`, built from code/cgame before the C was deleted) with a quake3 of that time (today's links its modules in and loads no .so), and `Q3H_NATIVE=cgame harness/avidemo.sh ref-cnative ref-a-cnative` remakes that capture (it predates 367e248, so today's Rust cgame no longer equals it).

`Q3H_GAME=missionpack` (default `baseq3`): every run plays Team Arena, `+set fs_game missionpack`, client and server, reference and ours. The basepath (`build/harness-out/basepath-missionpack`) holds the baseq3 paks plus Team Arena's: Steam's `missionpack/pak0.pk3` and the 1.32 point release's `pak1-3.pk3` from `build/reference/game/missionpack` (Steam ships only pak0; pak2 has the 1.32 cgame, qagame and ui QVMs the reference runs). Logs are in `HOME/missionpack/`, and Q3H_NATIVE runs the missionpack modules (q3game-mp, q3cgame-mp, q3ui-mp). Two scripts take part:

- `maps.sh BUILD RUN [REFRUN]`: every map in Team Arena's paks (21, `texturegrab` among them). The reference capture is `maps-ref-mp`: `Q3H_GAME=missionpack harness/maps.sh ref maps-ref-mp`.
- `botmatch.sh BUILD RUN [MIN] [MAP] [GAMETYPE]`: a team match on `mpteam1` (default), GAMETYPE `ctf` (default) or `1fctf`, capturelimit 8; sarge and doom on red with the client, which joins with `team red`; major, visor and anarki on blue. It passes when the match reaches the timelimit or the capturelimit, the client joins red and never drops, bots frag, the Q3H_NATIVE modules run natively for the whole match, and no sanitizer reports.

`net.sh` runs under either game. `gate.sh`, `avidemo.sh`, `timedemo.sh` and `download.sh` are baseq3 only (four.dm_68, the download mod) and stop under missionpack.

First runs (2026-12-09), shipped 1.32 QVMs: `maps-ref-mp` 21/21; `x64-vk` 21/21 with warnings identical to it, once `com_hunkMegs` defaulted to 128 (at 56, x64's larger hunk use failed mpteam5 with `Hunk_Alloc failed`); `botmatch.sh x64-vk-asan ... 5` CTF on mpteam1: PASS, 18 frags, the client on red, 0 sanitizer reports. `gate.sh x64-vk` with the harness change: PASS.

Image runs use a private Xvfb (Mesa llvmpipe) by default: deterministic and
no windows on the desktop. `Q3H_DISPLAY=host` uses `$DISPLAY` (the GPU).

## Reference baseline (Stage 0, 2026-12-07)

Create it with:

    harness/avidemo.sh ref ref-a
    harness/maps.sh ref maps-ref

| Measurement | Result |
| --- | --- |
| ref vs ref, llvmpipe, 630 frames | 630 bit-identical |
| ref vs ref, radeonsi (GPU), 630 frames | 630 bit-identical |
| llvmpipe vs radeonsi | min 41.3 dB, mean 49.0 dB, 0 identical |
| `r_gamma 1.02` vs ref (llvmpipe) | min 38.1 dB, mean 45.1 dB |
| `cg_fov 91` vs ref (llvmpipe) | min 19.8 dB, mean 26.5 dB |
| timedemo frames | 1260 (llvmpipe and GPU) |
| timedemo, GPU, `vblank_mode=0`, 3 runs | 991.3 / 992.1 / 992.9 fps |
| timedemo, llvmpipe | 277.8 / 300.9 fps |
| maps | 36/36 enter the game; warnings stable across runs |
| net ref server <- ref client | pass |

The noise floor is zero: the reference is bit-identical to itself on both
rasterizers. The pass threshold (`threshold`) is 50 dB per frame. That is
above a 2% gamma change (38.1 dB) and above a change of rasterizer (41.3 dB),
so both would fail, while a few pixels off by a few levels (well above
60 dB) pass.

## Stage 1: x64 C build (2026-12-07)

`gate.sh x64` and `gate.sh i386`, plus `botmatch.sh x64-asan botmatch-x64-asan 10`:

| Measurement | x64 | i386 |
| --- | --- | --- |
| four.dm_68 vs ref, 630 frames | min 52.25 dB (frame 36), mean 72.4, 0 below 50 | min 56.05 dB, mean 95.6, 107 identical |
| timedemo frames | 1260 | 1260 |
| timedemo, llvmpipe | 243.3 fps | 301.2 fps |
| timedemo, GPU, `vblank_mode=0` | 983.6 fps | 977.5 fps |
| maps | 36/36, warnings identical | 36/36, warnings identical |
| net: our server <- ref client, ref server <- our client (`sv_pure 1`) | pass, pass | pass, pass |
| download.sh | pass | pass |
| 10-minute bot match, `x64-asan` server and client | pass: 143 frags, 0 sanitizer reports | |

x64 runs the QVMs in the interpreter (no JIT), hence the lower llvmpipe
rate; on the GPU the game is not CPU-bound. id's 1.32c `q3ded` fails
`download.sh`: it starts sending `baseq3/pak0.pk3` when asked, and it
refuses traversal names without logging them.

## Stage 2: SDL3, Vulkan, Rust ports (2026-12-08)

Builds: `x64-sdl` (SDL3 window, input and sound; GL), `x64-vk` (SDL3 and
the q3vk Vulkan backend, `r_glDriver vulkan`, plus the Rust ports), and
`x64-vk-asan`. For a build whose name contains `vk`, the harness passes
`r_glDriver vulkan`, turns on Khronos validation (lavapipe under Xvfb) and
fails on any validation error. Timedemos run with validation off.

`x64-vk` and `x64-vk-asan` link the system SDL3 (libsdl3-dev 3.4.2,
`-DQ3_SDL_BUNDLED=OFF`), which has the PulseAudio and PipeWire audio
drivers the bundled build lacked: with `s_initsound 1` the client logs
`SDL audio driver pipewire`. The harness keeps `s_initsound 0`, so image
runs stay deterministic. With the system SDL3: four.dm_68 min 51.44 /
mean 71.3 dB, timedemo 1260 frames at 267.6 fps on lavapipe, maps, net
and download pass, 0 validation errors; ASan bot match 69 frags, 0
reports. `Q3H_NO_DESKTOP=1 gate.sh` skips the one step that opens a window
on the desktop (the GPU timedemo).

| Measurement | x64-sdl | x64-vk, md4 + huffman in Rust | x64-vk, + msg in Rust |
| --- | --- | --- | --- |
| four.dm_68 vs ref, 630 frames | min 52.25 dB (frame 36), mean 72.4, 0 below 50 | min 51.44 dB (frame 36), mean 71.3, 0 below 50 | min 51.44 dB, mean 71.3 |
| Vulkan validation (avidemo) | | 0 errors, 0 warnings | 0 errors, 0 warnings |
| timedemo frames | 1260 | 1260 | 1260 |
| timedemo, llvmpipe / lavapipe | 253.6 fps | 204.5 fps | 214.2 fps |
| timedemo, GPU, `vblank_mode=0` | 979.8 fps | 913.0 fps (RADV) | 908.4 fps (RADV) |
| maps | 36/36, warnings identical | 36/36, warnings identical | 36/36, warnings identical |
| net, both directions (`sv_pure 1`) | pass, pass | pass, pass | pass, pass |
| download.sh | pass | pass | pass |
| ASan bot match, server and client | 10 min: 163 frags, 0 reports | 10 min: 166 frags, 0 reports, 0 validation errors | 5 min: 67 frags, 0 reports, 0 validation errors |

q3vk against the GL build (x64-sdl) differs by min 55.5 dB, mean 77.4:
about 240 of 921,600 bytes per frame, nearly all by one level, plus a few
single-pixel triangle edges.

Each Rust port has comparison tests that run the original C (crate
`q3ref`, built with its names prefixed `ref_` from `upstream/code` with
`upstream-patches/` applied) and the port side by side on proptest input:
`cargo test -p qcommon --release` in `rust/` (`PROPTEST_RNG_SEED` fixes
the seed).

### Rust ports, one gate each (x64-vk)

Each port replaces one C file and must pass `gate.sh x64-vk` (Khronos
validation on, any error fails) and a 5-minute ASan/UBSan bot match before
it is committed. The differential tests (`rust/qcommon/tests/compare_*.rs`)
run the C and the port side by side; "found" lists differences they turned
up in the C.

| Port | four.dm_68 vs ref (min / mean dB) | timedemo frames, lavapipe / GPU fps | maps, net, download | validation errors | ASan bot match | Differential tests; found |
| --- | --- | --- | --- | --- | --- | --- |
| md4.c, huffman.c | 51.44 / 71.3 | 1260, 204.5 / 913.0 | pass | 0 | 10 min, 166 frags, 0 reports | 20000 cases each |
| msg.c | 51.44 / 71.3 | 1260, 214.2 / 908.4 | pass | 0 | 67 frags, 0 reports | 7 tests x 20000 cases; OOB 16-bit reads are unsigned, `MSG_ReadDeltaKey(32)` reads past `kbitmask` |
| cvar.c | 51.44 / 71.3 | 1260, 221.5 / 912.4 | pass | 0 | 69 frags, 0 reports | random call sequences, 120000 cases; `set` overflows its 1024-byte buffer by up to 2 bytes per argument (not reachable from a 1023-character command line) |
| cmd.c | 51.44 / 71.3 | 1260, 217.0 / 925.8 | pass | 0 | 75 frags, 0 reports | random call sequences against cvar.c as well, 3000 cases a run, plus buffer edges; `Cmd_Args` overflows its 1024-byte buffer on lines over 1023 characters, the tokenizer on more than 9216 |
| unzip.c (with its zlib 1.1.3 inflate) | 51.44 / 71.3 | 1260, 214.8 / 898.7 | pass | 0 | 81 frags, 0 reports | random and damaged zips, sync-flushed, fixed-code and handmade deflate streams, the open file's stream state compared after every read, 30 seeds x 1000 cases; 11 of 11 planted inflate bugs caught (one as a hang). miniz stops at a different point from zlib 1.1.3, so the inflate is ported too. zlib 1.1.3 frees the code lengths twice when a corrupt stream runs out of huft space, and unzip.c loops forever on a stored file claiming more than it holds and freads a whole local extra field (whose length it sign-extends) past the caller's buffer: the port stops at each |
| files.c | 51.44 / 71.3 | 1260, 266.4 / not run (no desktop) | pass | 0 | 69 frags, 0 reports | random game trees of dirs and pk3s, random handle sequences, pure lists and restarts, 20 seeds x 300 cases; cvar and cmd now run against the real file system too; 11 of 11 planted bugs caught. A unique open of a pk3 entry frees the shared handle's read state and goes on using it; extension tests read before short names; FS_ComparePaks passes a NULL name; 256-character pk3 entry names lose their terminator; negative FS_Read/FS_Write lengths; `exec ""` scans below the empty name in COM_DefaultExtension (undefined) and can end in the fatal "FS_ReadFile with empty name" |
| cm_load.c, cm_patch.c, cm_polylib.c, cm_test.c, cm_trace.c | 51.44 / 71.3 | 1260, 267.8 / not run (no desktop) | pass | 0 | 81 frags, 0 reports | generated BSPs (brushes, patch meshes, submodels, areas and vis) and every map in the Steam pak0 (read from the pak at run time, skipped without it), point, box, capsule, sphere and cylinder traces, contents, area bits, windings and facet planes; 7 tests, a 50000-case run (1 million traces); 15 of 19 planted bugs caught; two of the rest are equivalent (CM_Trace's offset halved in float is exact; WindingArea's float sum done in double and rounded once gives the same float), and two change a value by at most one ulp, which no generated or shipped map shows (TraceThroughTree's frac rounded twice in float; AddFacetBevels testing against 0.1f, which differs only at exactly 0.1f). CM_AddFacetBevels writes past borderPlanes into the next fields of the static facet array (kept); CM_EdgePlaneNum reads planes[-1] on a doubly degenerate grid cell; ClipWindingEpsilon and ChopWindingInPlace write past the winding before reporting "points exceeded estimate"; a vis lump shorter than its header memcpys a negative length |
| vm_interpreted.c | 51.44 / 71.3 | 1260, 257.6 (257.7, 259.2 rerun; 267.8 before) / not run (no desktop) | pass | 0 | 81 frags, 0 reports | random well-formed programs (every op, nested calls, syscalls that enter the VM again, forward branches, block copies, stores into the image) run by both, the return value, syscalls, vm_t and whole image compared, 5 seeds x 100000 programs; the three .qvm files in pak0 prepared by both; 16 of 16 planted bugs caught. About 3.5% slower on the timedemo, from the checks below. OP_BCOM writes ~top into the slot below the top and keeps the top (kept); OP_BLOCK_COPY clamps its count for the source and then the destination, and the second clamp can undo the first, so the source runs up to 252 bytes past the image; a word load masked to the last bytes of the image reads past it; outside DEBUG_VM nothing checks the operand stack, the pc, jump targets or the program stack: the port stops at each with an ERR_DROP |
| vm_interpreted.c, checked per segment | 51.44 / 71.3 | 1260, 266.9, 265.5, 265.2 (258.2 checked per instruction, 267.7 with the C) / not run (no desktop) | pass | 0 | 73 frags, 0 reports | The operand-stack and pc checks move to load time: VM_PrepareInterpreter works out, for every code position, the segment that starts there (to the next branch, JUMP, CALL or LEAVE) and how far it moves the operand stack; a segment runs unchecked when one test on entry shows no check in it could fail, and checked otherwise, stopping where and how it did. Still checked as it runs: load and store addresses, the program stack at CALL, LEAVE, ARG and syscalls, JUMP and CALL targets, return addresses. OP_CVFI is one cvttss2si; a syscall's 16 arguments are read in one range check when inside the image. Tests: the programs as before (5 seeds x 100000) and malformed ones (19 by hand at the bounds, 3 x 10000 generated with bytes changed) run by the port and by the 11d19e1 interpreter, which must agree to the error; 27 of 27 planted bugs caught (16 before, 11 in the analysis and fast path) |


### After the cleanup (C oracle in upstream/)

The tree builds only x64-vk; id's C is the `upstream/` submodule and the
differential tests build their reference from it plus `upstream-patches/`.
From a fresh `git clone --recurse-submodules` of the branch, built from
clean (system SDL3 3.4.2):

| Check | Result |
| --- | --- |
| `cargo test --release -p qcommon` | pass, default seed and `PROPTEST_RNG_SEED` / `VM_MALFORMED_SEED` 101, 102, 103 |
| One planted bug per module (md4, huffman, msg, cvar, cmd, unzip, files, cm, vm_interpreted) | 9 of 9 caught as mismatches against the upstream oracle |
| `Q3H_NO_DESKTOP=1 gate.sh x64-vk` | PASS: four.dm_68 min 51.44 / mean 71.27 dB, 0 validation errors; timedemo 1260 frames, 269.7 fps on lavapipe; maps 36/36, warnings identical; net both ways; download |
| `botmatch.sh x64-vk-asan ... 5` | PASS: 84 frags, 0 sanitizer reports |

### The rest of the C to Rust (build/rust-port-brief.md)

One commit per step, each with differential tests against id's C
(`upstream/` plus `upstream-patches/`), planted bugs, `gate.sh x64-vk` and a
5-minute ASan bot match. The full rows are in
`build/harness-out/port-report.md`.

| Step | four.dm_68 vs ref (min / mean dB) | timedemo frames, lavapipe fps | maps, net, download | validation errors | ASan bot match | Differential tests; planted bugs |
| --- | --- | --- | --- | --- | --- | --- |
| 1: common.c, net_chan.c, vm.c, fs_printf.c, q_struct_sizes.c, q_shared.c, q_math.c | 51.44 / 71.27 | 1260, 260.9 | pass | 0 | 67 frags, 0 reports | compare_q_shared (29 tests) and compare_common (12 tests); 30 of 31 planted bugs caught, the survivor equivalent |
| 2: unix_*, linux_*, sdl/*, null/* (q3platform, q3sdl, q3null) | 51.44 / 71.27 | 1260, 261.8 | pass | 0 | 69 frags, 0 reports | 51 tests against q3ref-platform (upstream for unix and null; for sdl the fork's own C, replaced by behavioural tests in 3cc0013); 78 of 79 planted bugs caught, the survivor equivalent |
