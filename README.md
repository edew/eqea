# Quake III Arena in Rust

id Software's GPL Quake III Arena (1.32) as a Rust program: SDL3 for the
window, input and sound, Vulkan for rendering, x86-64 Linux. There is no C
in the build. It plays id's game data (baseq3 and Team Arena), runs the
shipped QVMs, and talks protocol 68 to the real 1.32 binaries.

## Run it

You need Rust (stable), the Vulkan loader and `glslc`, and SDL3
(`sudo apt install libvulkan-dev glslc libsdl3-dev`). You also need the
game's paks, for example from Steam:

    cd rust
    cargo run --release --bin quake3 -- +set fs_basepath "$HOME/snap/steam/common/.local/share/Steam/steamapps/common/Quake 3 Arena"

`--bin q3ded` is the dedicated server. The game modules (game, cgame, ui)
are linked into the executables. `+set vm_game 0` (or `vm_cgame`, `vm_ui`)
runs the Rust module instead of the pak's QVM.

## How we know it is right

The reference is the real game: id's 1.32c Linux binaries and the Steam
paks. It is not our reading of the source. `harness/gate.sh x64-vk` builds
nothing; it runs `build/x64-vk` (made with `cargo xtask dist x64-vk`) and
checks it against them:

- **The demo:** `four.dm_68` is rendered frame by frame (630 frames) and
  compared with 1.32's capture. Every frame must be at least 50 dB PSNR.
  That is above the difference a change of rasterizer makes, so a 2% gamma
  shift fails.
- **Every map:** all 36 baseq3 maps load, with the same warnings as 1.32.
- **The network:** our server takes a 1.32 client, and our client joins a
  1.32 server, with `sv_pure 1`.
- **Downloads:** a pure server's mod pk3 downloads, and path traversal is
  refused (CVE-2006-2082).

`Q3H_NATIVE="ui cgame game"` runs the same checks with the Rust modules in
place of the QVMs. `harness/botmatch.sh` plays a five-bot match to the time
limit (`--asan` builds check memory errors on the way). `Q3H_GAME=missionpack`
covers Team Arena. See `harness/README.md`.

`cargo test --release` (a few seconds) covers the few things the game
can't show: the QVM's bounds checks against a hostile module, struct sizes
fixed by the file and network formats, and some numeric details.

## Layout

| Path | What |
| --- | --- |
| `rust/q3client`, `rust/q3server` | The `quake3` and `q3ded` executables: each installs its host and modules and calls the platform's main loop |
| `rust/qcommon` | Engine core: cvars, commands, filesystem and pk3s, collision, messages and netchan, the QVM interpreter |
| `rust/q3cl`, `rust/q3sv` | Client (with sound) and server |
| `rust/q3renderer`, `rust/q3vk` | The renderer, and the Vulkan backend it draws through (an OpenGL 1.x subset implemented on Vulkan) |
| `rust/q3game`, `rust/q3cgame`, `rust/q3ui` (and `-mp`) | The game modules. The `-mp` crates are Team Arena: the same source built with `cfg(missionpack)`, except `q3ui-mp`, which is Team Arena's own UI |
| `rust/q3botlib` | Bots: AAS navigation, movement, goals, chat |
| `rust/q3platform`, `rust/q3sdl`, `rust/q3null` | Unix platform layer; SDL3 window, input and sound; the dedicated server's null devices |
| `rust/q3shared`, `rust/q3bg`, `rust/q3uishared`, `rust/q3types`, `rust/q3host` | Shared code and types; the traits the executables install |
| `rust/q3jpeg-dec`, `rust/q3jpeg` | JPEG textures (a safe decoder) and screenshots (jpeg-6's encoder) |
| `harness/` | The checks against 1.32 |
| `upstream/` | id's original C (a submodule), for reading only. Nothing builds it |

## Where it stands

The port went file by file from the C, and it still reads like the C.
Globals are gathered into one owned state struct per crate, but most
functions are still `unsafe fn` over raw pointers into that state. Change
it where you work: pointers into state become indices, and `Com_Error`'s
longjmp becomes `Result`. The gate tells you if the game changed.

History is in git. These tags mark it:

- `m1-runnable-rust`: the engine is in Rust; the game modules are still QVMs.
- `m2-no-c`: everything is in Rust.
- `last-c-oracles`: the last commit that still has the C-vs-Rust
  differential tests (`rust/q3ref*`, about 100k lines). They proved the
  port, and they're gone now. Check them out from that tag if a refactor
  ever needs a line-by-line comparison with id's C again.
