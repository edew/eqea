# Quake III Arena in Rust

id Software's GPL Quake III Arena 1.32, in Rust, on x86-64 Linux:
- winit, gilrs and cpal for the window, input and sound, and wgpu (on
  Vulkan) for rendering.
- No C in the build.
- It plays id's data (baseq3 and Team Arena), runs the paks' QVMs, and
  talks protocol 68 to the real 1.32 binaries.

## Run

You need Rust and, to build and run, the ALSA and udev development files
(cpal, gilrs), a Vulkan driver, and xkbcommon's X11 library (winit's X11
backend loads it; Wayland needs only xkbcommon):

    sudo apt install libasound2-dev libudev-dev libvulkan1 libxkbcommon-x11-0

Then, with the game's paks (here from Steam):

    cd rust
    cargo run --release --bin quake3 -- +set fs_basepath "$HOME/snap/steam/common/.local/share/Steam/steamapps/common/Quake 3 Arena"

- `--bin q3ded` is the dedicated server.
- The game modules (game, cgame, ui) are compiled into the executables.
  `+set vm_game 0` (or `vm_cgame 0`, `vm_ui 0`) runs the Rust module instead
  of the pak's QVM.

## Check a change

The reference is the real game: id's 1.32c Linux binaries in
`build/reference/game/` (run in Steam Linux Runtime sniper), the Steam paks
(path in `harness/common.sh`) and `Xvfb` (which also needs
`libxkbcommon-x11-0`, for winit). Capture the reference once:

    harness/avidemo.sh ref ref-a                          # four.dm_68, 630 frames
    harness/maps.sh ref maps-ref                          # the 36 baseq3 maps
    Q3H_GAME=missionpack harness/maps.sh ref maps-ref-mp  # the 21 Team Arena maps

Then, for every change:

    cd rust && cargo test --release && cargo xtask dist x64-vk && cd ..
    Q3H_NATIVE="ui cgame game" harness/gate.sh x64-vk quick   # about 30 s, while iterating
    Q3H_NATIVE="ui cgame game" harness/gate.sh x64-vk         # about a minute, before landing

The gate checks the demo frame by frame (50 dB PSNR against 1.32), all 36
maps (warnings identical to 1.32), network play both ways, and downloads.
`Q3H_NATIVE` (any subset of `ui cgame game`) runs our Rust modules instead of
the QVMs; with `cgame`, the Rust and QVM cgames must draw identical frames.

For game, bot or memory changes, also:

    cd rust && cargo xtask dist x64-vk-asan --asan && cd ..
    Q3H_NATIVE="ui cgame game" harness/botmatch.sh x64-vk-asan botmatch 3
    Q3H_GAME=missionpack Q3H_NATIVE="ui cgame game" harness/maps.sh x64-vk maps-mp maps-ref-mp

For changes that must not move a pixel: `harness/golden.sh x64-vk` (every
frame of 14 scenes must match `harness/golden/*.sha256`).

For window and input changes: `harness/input.sh x64-vk` (about 80 s).
It drives the client on Xvfb with fake X input (xdotool, unpacked without
root into `build/xdo`: `apt-get download xdotool libxdo3`, `dpkg-deb -x`) and
checks the log: binds, typed console text, mouse buttons, wheel and motion,
`vid_restart` into fullscreen and back, and window resizes. No gamepads.

## Code

- `rust/` is a Cargo workspace. Crates map to id's directories:
  - `qcommon`: engine core.
  - `q3cl`, `q3sv`: client and server.
  - `q3renderer` and `q3vk`: the renderer and its wgpu backend.
  - `q3game`, `q3cgame`, `q3ui`: the game modules. `q3bg` is the bg_*.c
    code they share, and `q3uishared` is Team Arena's menu framework
    (ui_shared.c).
  - `q3botlib`: bots.
  - `q3jpeg`: the JPEG decoder and encoder (id's jpeg-6).
  - `q3platform`, `q3sdl`: the platform layer (winit, gilrs, cpal; the name
    is historical). `q3host`: the traits qcommon calls upward through.
  - `q3client`, `q3server`: the `quake3` and `q3ded` executables.
  - `q3types`, `q3shared`: the C headers' types and q_shared.c.
  - `q3core`: safe primitives the others share (`Global`, libc's
    `rand`/`atof`/`localtime`, a software x87 `long double`, C-string
    copies). `q3zero`: all-zero values and word views of plain-data
    structs, the one crate left with `unsafe` (see below).
  - `xtask`: `cargo xtask dist`, the builds the harness runs.
- The `-mp` crates (`q3bg-mp` too) are Team Arena: the same source built with
  `cfg(missionpack)`. `q3ui-mp` is the exception, with its own source.
- `upstream/` is id's original C, as a submodule. It is for reading; nothing
  builds it.

The code is a close translation of the C, in safe Rust. Each crate's globals
sit in one state struct in a `Global`, entered once at an engine entry point
and passed down as `&mut`. Errors are `ComResult`s in the engine and end at
Com_Init or Com_Frame. The game modules, botlib and the renderer raise them
instead (qcommon/src/raising.rs, q3shared/src/error.rs). Make it idiomatic
where you are working, and let the gate tell you whether the game changed.

## Plan: safe Rust

**Done.** Every crate except q3zero is `#![forbid(unsafe_code)]`, and
nothing hands out `&'static mut` to global state (`harness/errs.sh --done`
is the check; q3zero's `Zeroed` and `Words` are the only `unsafe` left). The gate, the golden
frames, the ASan botmatch and the Team Arena maps and botmatch pass. The text below is how it was done.

The goal was `#![forbid(unsafe_code)]` in every crate, and no functions
handing out `&'static mut` to global state.

**Why it was slow.** Removing `unsafe` one crate at a time, keeping
the gate green after every small step, managed about 400 `unsafe` a day.
The `unsafe` lives in signatures that cross files and crates: C-string
pointers into qcommon's Cvar, Cmd, FS and Info functions, float pointers for
vectors, void pointers, entity and struct pointers, and the `st()`/`game()`/
`cm()` accessors. An agent confined to one crate cannot change them, and an
agent that does must fix every caller itself, one after another.

**The approach: settle the signatures first, then let the compiler hand out
the work.** It is how the C was ported in a day: types first, then every
file in parallel.

1. **Settle the signatures, one wave at a time.** One agent writes the type
   guide below into this README, then rewrites only the declarations in the
   wave's crates: every struct field and function signature in safe form,
   `unsafe fn` becomes `fn`, and each crate gets `#![forbid(unsafe_code)]`.
   Callers in crates not yet converted get simple adapters. Bodies stay
   untouched, so the crates stop compiling on purpose.
2. **Fan out over the compiler errors.** `cargo check` errors, split by file,
   are the to-do list. Up to 10 agents work in the same checkout, each on its
   own files: no worktrees, no merges, no signature changes. Each makes its
   files compile against the settled signatures and leaves the arithmetic
   exactly as it is. An agent that cannot fit a signature reports it.
3. **Gate once per wave**, then commit. If the gate fails, rerun it with each
   Rust module swapped for its QVM to find which one broke.

The waves follow the crate dependencies:

| Wave | Crates |
| --- | --- |
| W0 | q3types, q3shared, the module traits (`q3shared/src/modules.rs`) |
| W1 | q3game, q3cgame, q3ui, q3ui-mp, q3botlib, q3bg, q3uishared |
| W2 | qcommon, q3renderer, q3platform, q3host |
| W3 | q3cl, q3sv, q3sdl, q3client, q3server |

W0 and W1 were the pilot; W2 and W3 ran the same way. q3raw, the adapter the
unconverted crates used, and the zone and hunk allocators are deleted.

**Type guide** (settled by the pilot; a module crate is `forbid(unsafe_code)`):
- Strings in: `&CStr` (literals `c"..."`). Out buffers: `&mut [c_char]`, its
  length being the C's size argument. Strings returned from a ring buffer
  (`va`, `Info_ValueForKey`, `COM_Parse`'s token): an owned `CString`. A
  parse cursor (`char **`): `&mut Option<&[c_char]>`. Formatting: the macros
  `va!`/`com_sprintf!` take a `c"..."` format and format as the QVM does
  (q3shared `qvm_format`), no libc. `com_printf!`, `com_error!` and the
  other print macros go through `cfmt!`, which formats as glibc's
  `snprintf` does (q3shared `c_snprintf`, the same code with `%e`/`%g`,
  `%p` and `*`; checked against the real `snprintf` by
  `rust/q3shared/tests/c_format.rs`). Its arguments are the C's, with no
  raw pointer among them: `c"..."` or `&CStr` (`Option<&CStr>` for a
  `char *` that may be NULL, printed "(null)") or a `&[c_char]` buffer for
  `%s`, `f64` for floats, an address (`usize`) for `%p`.
- Vectors: `&vec3_t` in, `&mut vec3_t` out (`Option<&mut vec3_t>` if the C
  allows NULL), axes `&[vec3_t; 3]`. An out-parameter that aliased an input
  takes one `&mut` or a copy.
- Pointers to state become indices: an entity is an `EntRef` (cgame:
  `cx.cent(e)`/`cx.cent_mut(e)`), a client a `usize` into `cgs.clientinfo`, a
  local entity a slot in its `ListPool`, a snapshot a slot (`Idx`). A pointer
  to a value that is only a local (refEntity_t, trace_t) is `&`/`&mut`.
- Out-parameters: return values (or `&mut` of the caller's local).
- Global state: the state is the first parameter, named for its crate
  (`cx: Cx` in cgame, `r: &mut Renderer`, `sv: &mut ServerState`, `cl:
  &mut ClState`, or `g: &mut ClGuard` where the callee can release it), taken
  at an engine entry by `enter()` (a guard that owns the state until it is
  dropped, so a second entry panics; the states live in thread-local cells
  declared with `global!`); never an accessor. A call that can come back into the same subsystem (a VM call,
  `Cmd_ExecuteString`, the event loop) is made with the state parked or
  released (`park(sv, ..)`, `g.released(..)`), never with a guard held.
- The game's own memory (entities, player states, a QVM's data segment) is
  reached by copy: `sv.gentity(n)` returns a copy, `sv.edit_gentity(n, f)`
  writes it back. A QVM's memory goes through `Vm::mem_read`/`mem_write`. A
  native game's arrays (`g.ents`, `g.clients`) are lent to the server
  (q3shared `lent`): the module's `Game` owns them while it runs and lends
  them when it is idle and around each call into the engine that can reach
  them (those `trap_` functions take `g` last and call `lent(g, ..)`); the
  server copies records out and in through the `GameMemory` trait.
  Callbacks the module hands to library code (pmove's trace, ui_shared's
  display context) become a trait object or a closure that borrows what it
  needs, not a function pointer that re-enters the state.
- A module's globals start over at VM_Create (as id's dlclose and dlopen
  did) through the crate's `reset()`, which puts each `Global` back to its
  initial value.
- C strings: std has no safe borrowed view of `[c_char]` as `[u8]`, so
  q3core's `cstr_raw` copies: `cstr(&buf)` is an owned `CString`, `bytes` a
  `Vec<u8>`, `chars(&CStr)` a `Vec<c_char>`, `with_bytes_mut` runs a closure
  on a copy and copies it back. A function that returns a string out of a
  buffer returns a `CString`.
- Bytes of a plain struct, `mem::zeroed`, `from_raw_parts`: gone. Zero values
  come from `q3zero::zeroable!`/`zeroed()` and word views from
  `q3zero::words!`: q3zero is the one crate left with `unsafe` (its macros
  expand to it inside forbid crates). `LongDouble` is a software x87,
  bit-identical to the hardware; `localtime` reads the TZif file (`$TZ` or
  /etc/localtime) in safe Rust, and `raise` is an abort.

**Dependencies, a separate track.** For no `unsafe` in our own code, SDL3
and ash gave way to winit, cpal, gilrs and wgpu. q3vk is a wgpu backend with
`#![forbid(unsafe_code)]` and no shader compiler in the build (WGSL); q3sdl
(winit, gilrs, cpal), q3platform and q3host are `forbid(unsafe_code)` too.
wgpu validates and encodes every draw, which cost frame rate (the GPU
timedemo fell from 950 fps to 820); q3vk does that, the queue submission and
the present on a worker thread, while the game runs the next frame, and the
timedemo is back to about 925 fps on the RX 6800 XT. On lavapipe (Xvfb) it
is 233 fps against ash's 361.
