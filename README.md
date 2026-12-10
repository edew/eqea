# Quake III Arena in Rust

id Software's GPL Quake III Arena 1.32, in Rust, on x86-64 Linux:
- SDL3 for the window, input and sound, and Vulkan for rendering.
- No C in the build.
- It plays id's data (baseq3 and Team Arena), runs the paks' QVMs, and
  talks protocol 68 to the real 1.32 binaries.

## Run

You need Rust, SDL3, Vulkan and `glslc`:

    sudo apt install libsdl3-dev libvulkan-dev glslc

Then, with the game's paks (here from Steam):

    cd rust
    cargo run --release --bin quake3 -- +set fs_basepath "$HOME/snap/steam/common/.local/share/Steam/steamapps/common/Quake 3 Arena"

- `--bin q3ded` is the dedicated server.
- The game modules (game, cgame, ui) are compiled into the executables.
  `+set vm_game 0` (or `vm_cgame 0`, `vm_ui 0`) runs the Rust module instead
  of the pak's QVM.

## Check a change

The reference is the real game: id's 1.32c binaries and the paks.

    cargo test --release                                  # seconds
    cargo xtask dist x64-vk && cd .. && Q3H_NATIVE="ui cgame game" harness/gate.sh x64-vk

The gate takes about 2 minutes. It checks four things against 1.32:
- the demo, frame by frame;
- all 36 maps;
- network play in both directions;
- downloads.

See `harness/README.md`.

## Code

- `rust/` is a Cargo workspace. Crates map to id's directories:
  - `qcommon`: engine core.
  - `q3cl`, `q3sv`: client and server.
  - `q3renderer` and `q3vk`: the renderer and its Vulkan backend.
  - `q3game`, `q3cgame`, `q3ui`: the game modules.
  - `q3botlib`: bots.
  - `q3platform`, `q3sdl`: the platform layer.
  - `q3client`, `q3server`: the `quake3` and `q3ded` executables.
- The `-mp` crates are Team Arena: the same source built with
  `cfg(missionpack)`. `q3ui-mp` is the exception, with its own source.
- `upstream/` is id's original C, as a submodule. It is for reading; nothing
  builds it.

The code is a close translation of the C. Each crate's globals sit in one
state struct. Most functions are still `unsafe fn` over raw pointers into
that state. Errors are `ComResult`s in the engine and end at Com_Init or
Com_Frame. The game modules, botlib and the renderer raise them instead,
and so do the engine functions they call through a C ABI
(qcommon/src/raising.rs, q3shared/src/error.rs). Make it idiomatic where you are working, and let
the gate tell you whether the game changed.
