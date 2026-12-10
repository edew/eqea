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


| Script | What it checks |
| --- | --- |
| `avidemo.sh BUILD RUN [FPS]` | Plays `four.dm_68` with `cl_avidemo 10`: 630 TGA frames at fixed 100 ms game-time steps. |
| `compare.sh REFRUN RUN [DB]` | Per-frame PSNR (ImageMagick's `compare -metric PSNR` formula, in `tgacmp.rs`) against the reference capture; every frame must be >= `threshold`. |
| `timedemo.sh BUILD RUN` | `timedemo 1`: must report 1260 frames. With `Q3H_DISPLAY=host`, timing on the GPU with `vblank_mode=0`. |
| `maps.sh BUILD RUN [REFRUN]` | `+map` for each of the 36 shipped maps; the client must enter the game, and the warning/error lines must equal the reference's. |
| `net.sh SERVER CLIENT RUN` | SERVER's `q3ded` with `sv_pure 1` on q3dm17 with a bot; CLIENT joins with `+connect localhost` and must enter the game. |
| `download.sh SERVER CLIENT RUN` | Auto-download (CVE-2006-2082): a pure server serves a mod pk3 of our own, which the client must download; traversal paths, non-pk3 files and id paks must be refused. |
| `gate.sh BUILD` | All of the above against the reference captures. |
| `botmatch.sh BUILD RUN [MIN] [MAP] [GAMETYPE]` | A pure server with five bots plays to the timelimit with a client connected; with `x64-asan`, any ASan/UBSan report fails it. Under `Q3H_GAME=missionpack`, a CTF or one-flag CTF team match (below). |

Measure fps on the GPU (`Q3H_DISPLAY=host`), builds alternated back to back; Xvfb fps is load noise.

`Q3H_NATIVE="ui cgame game"` (any subset): our builds run those modules natively (`vm_X 0`): the Rust modules linked into quake3 and q3ded (no .so files), `baseq3`'s or, with `fs_game missionpack`, Team Arena's; the reference always runs the shipped QVMs. E.g. `Q3H_NATIVE=ui harness/gate.sh x64-vk`. A build from before the modules were linked in that has them as `build/BUILD/$Q3H_GAME/*x86_64.so` (`build/ref-cnative`) still gets them through a basepath of its own (`build/BUILD/harness-base`).

With `cgame` in Q3H_NATIVE, gate.sh compares the demo twice against `ref-a`: with the QVM cgame (the engine) and with the native one. A native cgame drew four.dm_68 differently from the QVM (595 of 630 frames below 50 dB, id's C as much as the port) until q3cgame emulated 1.32's cgame.qvm where the demo shows it (367e248: bg_lib's rand, the centre-print y q3lcc folded to 143, the status-bar head in float); the rest is still double, so the native capture's margin is under 1 dB (min 50.96). `Q3H_REF_CNATIVE=ref-a-cnative` compares against id's C cgame built as a native module instead: `build/ref-cnative` holds it (`baseq3/cgamex86_64.so`, built from code/cgame before the C was deleted) with a quake3 of that time (today's links its modules in and loads no .so), and `Q3H_NATIVE=cgame harness/avidemo.sh ref-cnative ref-a-cnative` remakes that capture (it predates 367e248, so today's Rust cgame no longer equals it).

`Q3H_GAME=missionpack` (default `baseq3`): every run plays Team Arena, `+set fs_game missionpack`, client and server, reference and ours. The basepath (`build/harness-out/basepath-missionpack`) holds the baseq3 paks plus Team Arena's: Steam's `missionpack/pak0.pk3` and the 1.32 point release's `pak1-3.pk3` from `build/reference/game/missionpack` (Steam ships only pak0; pak2 has the 1.32 cgame, qagame and ui QVMs the reference runs). Logs are in `HOME/missionpack/`, and Q3H_NATIVE runs the missionpack modules (q3game-mp, q3cgame-mp, q3ui-mp). Two scripts take part:

- `maps.sh BUILD RUN [REFRUN]`: every map in Team Arena's paks (21, `texturegrab` among them). The reference capture is `maps-ref-mp`: `Q3H_GAME=missionpack harness/maps.sh ref maps-ref-mp`.
- `botmatch.sh BUILD RUN [MIN] [MAP] [GAMETYPE]`: a team match on `mpteam1` (default), GAMETYPE `ctf` (default) or `1fctf`, capturelimit 8; sarge and doom on red with the client, which joins with `team red`; major, visor and anarki on blue. It passes when the match reaches the timelimit or the capturelimit, the client joins red and never drops, bots frag, the Q3H_NATIVE modules run natively for the whole match, and no sanitizer reports.

`net.sh` runs under either game. `gate.sh`, `avidemo.sh`, `timedemo.sh` and `download.sh` are baseq3 only (four.dm_68, the download mod) and stop under missionpack.

First runs (2026-12-09), shipped 1.32 QVMs: `maps-ref-mp` 21/21; `x64-vk` 21/21 with warnings identical to it, once `com_hunkMegs` defaulted to 128 (at 56, x64's larger hunk use failed mpteam5 with `Hunk_Alloc failed`); `botmatch.sh x64-vk-asan ... 5` CTF on mpteam1: PASS, 18 frags, the client on red, 0 sanitizer reports. `gate.sh x64-vk` with the harness change: PASS.

Image runs use a private Xvfb (Mesa llvmpipe) by default: deterministic and
no windows on the desktop. `Q3H_DISPLAY=host` uses `$DISPLAY` (the GPU).

## Why 50 dB: the reference baseline (2026-12-07)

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
