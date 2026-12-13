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

The renderer is a function of a scene stream too: `+set r_sceneStream FILE`
records everything the client told the renderer (registrations by name,
every scene's refdef, entities, polys and lights, the 2D pictures, the
screenshot commands) and what the engine answered it (the clock of a 2D
frame, the collision map's debug polygons, a video map's frame), and the
console command `scenereplay FILE` plays a stream into a renderer that has
loaded nothing: no map, no game, no cgame (rust/q3renderer/src/scene_stream.rs
has the file format). `harness/scenes.sh x64-vk` records a stream of each
golden scene and replays it, and the frames must be golden's, hash for hash.

For changes that touch time, randomness, file listing or anything else the
simulation could read from the machine: `harness/replay.sh x64-vk` (about 3
minutes). Id's `com_journal` is back, at the `Platform` seam:

    quake3 ... +set journal 1 +set com_statehash 1   # record
    quake3 ... +set journal 2 +set com_statehash 1   # replay, same arguments

`journal 1` writes `journal.dat` (every event with its time) and
`journaldata.dat` (every other read: `Sys_Milliseconds` outside the event
loop, `time()` and the local time, host name lookups, `.cfg` files) into
fs_homepath's game directory. `journal 2` reads them back instead of asking
the machine: no clock, no input, no packets sent, no sleeping, so it runs as
fast as the CPU allows, and quits when the recording ends. Copy the home
directory first to replay it more than once. `com_statehash 1` prints
`statehash FRAME TIME SERVER CLIENT` per frame (FNV-1a over the server's
entities, player states and clients; the client's snapshot, usercmds and
the refdefs the cgame drew), also as `qcommon::common::Com_Outputs()`; two
runs agree when their `statehash` lines do. `q3sim` is q3ded on
`q3sim::SimPlatform` (virtual clock, scripted console, in-memory network):
`q3sim -script FILE ARGS...` with lines `MS command` runs a match at CPU
speed, and its output is a function of its script. replay.sh records and
replays a q3sim bot match, a q3ded one and the golden demo and mirror
scenes, and checks the hash streams, the frames and the golden sha256s.
`cargo test` runs the same on an empty game directory (q3sim/tests).

For game, cgame, netcode or server changes, the differentials (a few
minutes each; both also under `Q3H_GAME=missionpack`):

    harness/lockstep.sh x64-vk          # QVM against Rust: game (q3sim, 8 bot matches, 30 s), cgame (client replays, 3 min)
    harness/wire.sh x64-vk              # 1.32c's q3ded against ours: the snapshot streams (2 min)

`lockstep.sh` runs the pak's QVM and our Rust module on the same calls and
compares the whole state after every frame. The game side is `q3sim` bot
matches on several maps and game types, `vm_game 2` against `vm_game 0`:
`com_statehash 1`'s per-frame hashes must be equal, and if not, both are run
again to the first frame that differs with `com_statehash 3`, which prints
`statedelta FRAME server PATH = VALUE` for each entity, player state,
configstring and client-slot field that changed, and `statetrace` for each
trace and botlib call, and the script names the first line that differs
(`ent[2].s.pos.trDelta[0]`, `EA_View`). The cgame side records a local game
and golden's demo with the QVM cgame under `journal 1`, replays the journal
with the QVM cgame and with the Rust one, and compares what each handed the
renderer (registrations, every refdef, scene entity, poly and light, by
name) and the snapshot it was given. `wire.sh` has a spectator client record
a demo from the real 1.32c q3ded and from ours (QVM game, native game) on the
same map, and `q3wire diff` (`q3sim`'s sibling) decodes both and compares, at
each server time both hold, every field of every entity state, the baselines
and the configstrings. TODO.md lists the differences it knows
of; the scripts report those as KNOWN DEVIATION and fail on anything else.

`cargo test` also runs the property and fuzz tests of the netcode, parsers and
formats (q3core's `prng`, a tiny deterministic generator: no fuzzing
dependency). Each failure prints its seed; `Q3_FUZZ_ITERS=1000000 cargo test
--release -p qcommon --test fuzz_msg` (and `fuzz_net`, `q3shared`'s
`fuzz_info`, `q3jpeg`'s `fuzz_jpeg`, and the `fuzz_*` modules in `qcommon`
(BSP), `q3botlib` (scripts, precompiler, weights, chats, AAS) and
`q3renderer` (MD3, TGA, BMP, PCX)) runs them longer.

Snapshots and time travel (M5): `cargo test --release -p q3sim` (copies,
timelines, journals that go live, a recording put back to a snapshot),
`harness/hotreload.sh x64-vk` (the `last` journal, `+replay last +seek end`,
`+loadstate`, and `rewind` and `savestate`/`loadstate` in a running window
client, on Xvfb with fake X input), `harness/rewind.sh x64-vk` (what a
rewind costs after five minutes of play, against a replay from the start: two
jobs, `Q3H_REWIND_PART=play` and `=start`), and to find where two builds or
two argument lists part, `harness/bisect.sh BUILD_A BUILD_B SCRIPT ARGS...` or
`q3sim -bisect` (see M5).

`harness/fleet.sh x64-vk` (about 2 minutes) is the whole engine in one
process: `q3fleet` runs a server and 16 real clients, each an engine on a
thread of its own (`qcommon::host::install_for_thread`; every `Global`, `CvarCell` and
counter is per thread) on `q3sim::SimPlatform`'s virtual clock. The clients
are the quake3 client minus window, sound and renderer (a null `RefExport`
that answers what the cgame and ui need), their input a seeded random walk.
The network is in memory and lossy (5% lost, 1% duplicated, 40 to 70 ms
each way, all from the seed). Time moves in 10 ms ticks: every engine runs a
tick in parallel, then the packets they sent are routed in a fixed order, so
a run is a function of its arguments: the hash of every engine's
`com_statehash` stream, and of all of them at the end of each simulated
second, must be identical on a rerun (`q3fleet ... -seed N` prints them), and
on the pak's QVMs (`-qvm`) instead of the Rust modules: lockstep.sh's
differential with 16 human-style clients, which found the game's qsort (bg_lib's,
not glibc's, orders the scoreboard's ties). `Q3FLEET_STATEHASH=2
Q3FLEET_SERVER_LOG=FILE` keeps the server's statedelta lines of a run.
Three maps, 120 s of play each, by default; `Q3H_FLEET_FULL=1` plays the 10
minutes (about 3 minutes of CPU per run, one map). `cargo test` runs a small
fleet twice in its own process when the paks are there.

For window and input changes: `harness/input.sh x64-vk` (about 80 s).
It drives the client on Xvfb with fake X input (xdotool, unpacked without
root into `build/xdo`: `apt-get download xdotool libxdo3`, `dpkg-deb -x`) and
checks the log: binds, typed console text, mouse buttons, wheel and motion,
`vid_restart` into fullscreen and back, and window resizes. No gamepads.

## Code

- `rust/` is a Cargo workspace. Crates map to id's directories:
  - `qcommon`: engine core.
  - `q3cl`, `q3sv`: client and server (q3cl calls q3sv directly; q3sv
    reaches the client only through the few `Hooks` of `qcommon::host`).
  - `q3engine`: above qcommon, q3cl and q3sv: Com_Init, Com_Frame, the
    error handling and the config writing, which reach into both.
  - `q3renderer` and `q3vk`: the renderer and its wgpu backend.
  - `q3game`, `q3cgame`, `q3ui`: the game modules. `q3bg` is the bg_*.c
    code they share, and `q3uishared` is Team Arena's menu framework
    (ui_shared.c).
  - `q3botlib`: bots.
  - `q3jpeg`: the JPEG decoder and encoder (id's jpeg-6).
  - `q3sim`: `SimPlatform` (virtual clock, scripted events, in-memory
    network) and `q3sim`, the dedicated server on it. `q3fleet`: a server
    and N clients in one process on it.
  - `q3platform`, `q3sdl`: the platform layer (winit, gilrs, cpal; the name
    is historical). `Platform` (`qcommon::host`) is the one place effects
    enter (clock, events, files, UDP, and a client's input, window, sound and
    renderer, which default to none), and `qcommon::host::journal` journals it.
  - `q3client`: the `quake3` and `q3ded` executables.
  - `q3types`, `q3shared`: the C headers' types and q_shared.c.
  - `q3core`: safe primitives the others share (`Global`, libc's
    `rand`/`atof`/`localtime`, a software x87 `long double`, C-string
    copies, `libm`: musl's sin, cos, tan, atan2, acos, pow and hypot, the
    only ones the engine calls, so results do not depend on the system
    libm, and `hash`: the fixed hasher of the state hashes). `q3zero`: all-zero values (`T::ZERO`) and byte packing
    (`Pack`) of plain-data structs.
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

## Conventions

Every crate is `#![forbid(unsafe_code)]`, and nothing hands out
`&'static mut` to global state (`harness/errs.sh --done` checks both). Our
code has no `unsafe` outside tests; no dependency was added to get there.

Types, while the code is still C-shaped:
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
  declared with `global!`, and the cells' contents are the running `Engine`'s: see M4); never an accessor. A call that can come back into the same subsystem (a VM call,
  `Cmd_ExecuteString`, the event loop) is made with the state parked or
  released (`park(sv, ..)`, `g.released(..)`), never with a guard held.
  A parked state moves a box, not the state: `ServerState`, `Game` and
  `CgState` are `Box`es (q3core's `Reentrant`).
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
  come from `T::ZERO`/`zeroed()`: `zeroable!`/`zeroed_default!` wrap a
  struct's definition and build its `const ZERO` field by field (large ones
  still compile to a memset). Structs copied to or from QVM memory or
  delta-coded implement `Pack` (`zeroed_default! { pack ... }`): little-endian
  bytes at each field's `offset_of!`. `LongDouble` is a software x87,
  bit-identical to the hardware; `localtime` reads the TZif file (`$TZ` or
  /etc/localtime) in safe Rust, and `raise` is an abort.

**Big changes: settle the signatures, then let the compiler hand out the
work.** This is how the C was ported and made safe, and how M4 and the de-C
waves below run:
1. One agent rewrites only the declarations (struct fields, signatures) in
   a wave of crates. Bodies stay untouched, so the build breaks on purpose.
2. `cargo check` errors, split by file (`harness/errs.sh`), are the to-do
   list. Up to 10 agents work in one checkout, each on its own files, with
   no signature changes.
3. Gate once per wave, then commit. If the gate fails, rerun it with each
   Rust module swapped for its QVM to find which one broke.

The platform is winit, cpal, gilrs and wgpu (WGSL, no shader compiler in the
build). q3vk encodes, submits and presents on a worker thread while the game
runs the next frame: the GPU timedemo is about 925 fps on the RX 6800 XT
(ash did 913); on lavapipe it is about 233 fps against ash's 361.

## Plan: the engine as a value

Almost none of the 2026 state of the art is something Quake 3 lacks: ECS,
job systems, mesh shaders, rollback and WASM solve problems a 1024-entity
world does not have. What changed in 25 years is that engines became too big
to verify, and the best testing moved to databases (FoundationDB,
TigerBeetle: the whole system in a deterministic simulator, from a seed).
This port has four things almost no engine has together: the real 1.32
binary as a reference, id's game logic as deterministic bytecode (the
QVMs), a second, native implementation of that logic, and memory safety.

**The design: the whole engine is a value, and a frame is a function of that
value plus a journal of inputs.** The journal then serves tests, replays,
save states, time travel, bisection, netcode measurement and the edit-run
loop.

**Keep:** client/server even in single player; snapshots delta-coded against
the last acked one; usercmds and `bg_pmove` shared by game and cgame; the
event queue as the only way input enters; the QVM (the mod format, and now
a test instrument); the game/cgame split; fat entity arrays; cvars and the
console; id's data formats; the CPU renderer front end; botlib as it is;
the native modules, baseq3 and Team Arena; the whole harness.

**Throw away:** global state (every `Global`, `Slot`, cvar static and the
`park`/`lent` protocol); `qcommon::host`'s upward traits, leaving `Platform` as the
one place effects enter; three of the four copies of the module boundary;
the GL state machine and ash-era enums in the renderer; C types away from
the edges (`c_int`, `qboolean`, `&CStr` belong at the QVM ABI, the wire and
file formats); and any 1.32 quirk that nothing outside the engine can
observe. A quirk stays if a QVM, a peer on the wire, a file, or a pixel in
the 1.32 comparison can see it, and a test names that observer.

**Target:**

```
quake3, q3ded        bins: build an Engine, hand it a Platform, loop
q3platform           winit, cpal, gilrs, UDP, wall clock        (effects)
q3sim-platform       virtual clock, scripted input, simulated network,
                     journal record/replay                      (no effects)
q3engine             struct Engine { common, server: Option<Server>,
                                     client: Option<Client> }
                     fn frame(&mut self, events: &[Event]) -> Outputs
q3render             fn draw(&mut Gpu, &Scene); Scene is plain data
q3game               game, cgame, ui, bots' AI (baseq3 and Team Arena)
q3botlib             as today
q3vm                 the QVM interpreter and the generated syscall glue
q3net                msg, huffman, netchan, protocol 68: bytes <-> values
q3data               pk3, BSP, MD3, shaders, images, JPEG, RoQ: pure parsers
q3base               math, strings, errors, the wire/ABI structs
```

Rules: only `q3platform` performs effects; ownership replaces callbacks
(calls go down, values come back); every state struct is `Clone` and
hashable; every parser is a pure function with a fuzz target; no std
`HashMap` in simulation state, no wall clock, no system libm (one pinned
pure-Rust `sin`/`cos`/`atan2`/`pow` for engine, modules and QVM traps);
parallelism is across worlds, one thread inside each.

**Three rings of verification:** (1) state: journal replays give identical
hash streams, QVM game equals Rust game per entity per frame, snapshot and
restore are lossless, parsers and netcode survive fuzzing (`cargo test`,
seconds); (2) frames: golden captures, bit-identical (lavapipe, about a
minute); (3) the oracle: today's harness against 1.32, unchanged, and still
the definition of correct.

**Milestones.** Each lands with the full gate green.

- **M0. Clear the deck. Done.** Land `safe-zero-words`. Merge late-declared
  variables into their first assignment (`clippy --fix` with only
  `needless_late_init`; build both the baseq3 and missionpack cfgs after,
  since `--fix` renames variables unused in one of them). Delete dead code
  the compiler finds once `allow(dead_code)` is dropped. One set of vector
  helpers and string macros. botlib's five handle tables as one `Slots<T>`.
  Cvar tables from one macro.
- **M1. The journal and the virtual platform. Done.** Restore id's `com_journal`
  at the `Platform` seam: every `sysEvent_t` with its time and every other
  nondeterministic read (real time, `time()`, seeds, file-listing order).
  `SimPlatform`: a virtual clock, events from a journal or a script, an
  in-memory network. Route stray `milliseconds()` calls through it. Pin
  libm (a one-time re-bless of goldens is acceptable only if results
  differ in the last bit and not at the engine's precision). A per-frame
  state hash of server and client, under a cvar and in `Outputs`. Verify:
  record a session, replay it twice, identical hashes and frames; the
  golden sha256s do not move.
- **M2. Lockstep differential and the wire oracle. Done.** Run the QVM game and
  the Rust game side by side on the same calls and compare every entity
  and player state after each frame, naming the first differing field; the
  same for cgame. Replay a usercmd journal into the real 1.32 `q3ded` and
  ours and diff the snapshot streams field by field. Property tests and
  fuzz targets for the netcode, parsers and usercmd streams. Every known
  deviation from 1.32 is listed in TODO.md with the test that observes
  it.
- **M3. One module boundary. Done.** One declarative table per module
  (`q3shared/src/{game,cgame,ui}_table.rs`) generates the imports trait, the
  QVM dispatch and the modules' `trap_` shims, so the QVM and native paths
  cannot drift. Left for M4: the game's lent/park protocol in the shims.
- **M4. Instances, not globals. Done as values lent to threads; the fields
  were assessed and left (below).** An engine is a `q3core::engine::Engine`: a value that holds
  every piece of the engine's state at rest, and `engine.run(|| ..)` lends
  it to the calling thread for the length of the closure. The state is
  still declared where it is used, as a `Global` (a subsystem's struct), a
  `LocalI32` or `LocalBool` (a counter or flag), and read through the
  thread's cell, so no call site changed; what changed is who owns it. A
  cell registers itself with its thread the first time it holds state, so
  nothing lists them and a new `global!` is in the engine from its first
  use; on entry the thread's cells are emptied into an "aside" list and
  the engine's states put in, on exit (or unwind) the engine takes its
  states back and the aside list is restored. All of it is `Engine`'s
  state: the 40 `Global`s, the cvar table and its 197 `CvarCell`s
  (`CELLS`, a `Global` too), the counters, libc's `rand`, the journal, the
  host, the game's lent arrays, botlib's log and libvars, the bg_lib seeds.
  What belongs to the machine is not: the GPU and audio device (`q3vk`,
  `q3sdl`'s thread-locals) and the platform layer's tty, UDP socket, event
  queue and SDL input state, which are `platform_global!`s (a `global!` the
  engine neither lends nor copies: they stay on the thread). The modules' state stays behind the module
  boundary and is in the engine all the same: `Game`, `CgState`, `Ui`,
  botlib's tables and the lent arrays are `Global`s of the thread the
  module runs on, so they move with the engine that called it; a QVM's
  memory is in `VmState`.
  `q3fleet` is the proof: a server and 16 clients are 17 engines, each a
  value that a thread of its own runs a tick at a time, or (`-one-thread`)
  that one thread runs in turn, 17 engines interleaved tick by tick on one
  thread, with the same hash streams as a thread each (`harness/fleet.sh`,
  `cargo test -p q3fleet`). `quake3`, `q3ded` and `q3sim` each build an
  `Engine` and run in it. `Engine::try_clone` names what stops a copy
  (`Q3FLEET_UNCLONABLE=1 q3fleet ...` prints it per engine after a run).
  - *park.* Re-entry is inherent to 1.32's event order: the traps that make
    the server call the module again while the module is inside a call
    (trap_DropClient to ClientDisconnect, trap_BotUserCommand to
    ClientThink, trap_EA_SayTeam, trap_EA_Command and trap_BotEnterChat to
    ClientCommand), cgame's trap_UpdateScreen (the loading screen draws a
    frame through CG_DrawActiveFrame), and every `GAME_*` call (the module's
    traps enter the server's state), and Cbuf_ExecuteText(EXEC_NOW) in the
    server. Deferring any of them (a queue run after the outer call) would
    move events: a dropped client's ClientDisconnect would run after the
    code that dropped it, not inside it. So it stays, made cheap and one:
    the three hand-written copies (server, game, cgame; each swapped the
    whole state, the game's 54 KB and cgame's 1.4 MB, with a freshly built
    placeholder) are q3core's `Reentrant`, and the states are boxes, so
    `park` moves a pointer and keeps a spare box. `lent` stays: the native
    game owns its entity arrays and lends them around each trap that can
    reach them (a pointer swap too); the alternative, the server owning
    them, would make every entity access a call.
  - *qcommon::host* (once the q3host crate) is `Platform` and the journal. The Engine, Client, Server,
    Devices and Renderer traits and the `Host` struct are gone: qcommon no
    longer calls up. What it called is either below (the client's console
    print, S_ClearSoundBuffer, the unknown-command path of Cmd_ExecuteString,
    and what SV_SpawnServer and SV_Shutdown tell a local client) a field of
    `qcommon::host::Hooks` that q3engine sets at Com_Init, or moved up
    (Com_Init, Com_Frame, the error handling and the config writing are
    q3engine's; Com_EventLoop is q3cl's). q3cl calls q3sv directly. A
    dedicated engine (`Com_Init(.., dedicated = true)`: q3ded, q3sim, a
    fleet's server) skips the client, as the null client did. The devices and
    the renderer's GetRefAPI are `Platform` methods with no-op defaults;
    `q3sdl::host::PLATFORM` is quake3's whole platform.
  - *Fields.* Not done, and not worth it now. The 40 `Global`s and 197
    `CvarCell`s are reached from everywhere in a crate (a cvar is read in
    hundreds of places by name of its static), so named fields would pass a
    `Common` or `Server` through every signature below it (the 600-site
    rewrite), for no behaviour: the engine is already a value (clone, copy,
    run on any thread, hash), which is what the fields were for. What is
    left of the cells is that a function can reach state its signature does
    not name; the compiler no longer enforces this where it matters
    (`sv: &mut ServerState` is passed down), and a new subsystem should
    take its state as a parameter.
- **M5. Snapshots and time travel. Done.** `Engine: Clone`, `seek`, `rewind`,
  `savestate`, a bisect tool, and `cargo build` then `quake3 +replay last
  +seek end` as the hot-reload loop. A running `quake3` has them too: the
  console's `seek MS`, `rewind [SECONDS]`, `savestate NAME` and `loadstate
  NAME` put its engine back to a snapshot in memory and replay forward, in
  the same process.
  - *Clone.* Every state of the server and of the client is `Clone`
    (`Engine::try_clone` is `Ok` for q3sim, q3fleet's server and clients,
    the headless client and the window client). Cvars are handles
    (`CvarRef(u32)`) into a `CvarArena` that is a `Global` too, so a copy
    reads its own cvars.
    A file handle open for reading is reopened at its offset in the copy,
    one open for writing becomes a discard (a copy has no effects of its
    own); a VM copies its memory (`Vm::duplicate`), the native game's lent
    arrays are `boxed_clone`d, and the journal's two files are reopened at
    their positions. `q3sim::engine` has `SimEngine` (`snapshot`, `restore`,
    `fork`) and `Timeline`, a run with a snapshot every N frames:
    `seek(frame)` restores the nearest earlier snapshot and runs forward,
    `rewind(n)` is `seek(frame - n)`. `q3sim/tests/clone.rs`: copies of a bot
    match, on native modules and on the QVMs, run on identical input have
    identical `com_statehash` streams and differ when their input does, and a
    timeline sought back and forth reproduces the straight run's hash at
    every frame, also over a journal replay and across the journal's end.
    `cargo test -p q3fleet` plays a fleet again from copies of its engines
    (`Config.rewind_at`) to the same combined hash.
  - *A live window client.* What stopped it was not the window: the GPU
    device, the window, the audio stream are plain thread-locals outside the
    engine already. Five engine states were not `Clone` (the UDP socket, the
    terminal, SDL input, and two renderer scratch vectors); the first three
    are the machine's, not the game's, and became `platform_global!`s, the
    others `Clone`. What is left is a policy for what a restore keeps, and
    it is this (`q3client/src/timeline.rs`): the loop owns the `Engine` as a
    value and lends it to the thread one `Com_Frame` at a time; after
    each frame it takes a snapshot when `Q3_TIMELINE_MS` (5000) of the
    journal's clock have passed, keeping `Q3_TIMELINE_MAX` (16, about 15 MB
    each; 0 turns it off; `Q3_TIMELINE_COST=1` prints what each state's copy
    costs), and thinning the older ones (the first and the
    last three stay). A snapshot of a recording remembers the journal's
    two file positions (`qcommon::host::journal::Mark`; a snapshot made while
    replaying holds its own). `seek`/`rewind` ask the loop (`qcommon::host::travel`:
    a command runs inside the frame it would replace) for a restore:
    1. the snapshot is cloned (it stays, to be restored again), and its
       journal files are reopened for reading at the mark, in replay mode
       with the seek time: the events and the clock come from the journal
       (`Com_ResumeJournal`), so the replay is the frames of the first
       pass, at CPU speed: until it is live nothing is drawn or mixed
       (`q3shared::CATCHING_UP`; the back end still reads the clock where
       drawing would, so the journal's reads match, the 2D clock and
       projection are kept, and a frame that takes a `screenshot` is drawn,
       with the frame before it, as the screenshot command runs ahead of its
       frame; a shader with a cinematic is drawn always). Registration, the
       front end and every bit of CPU state are the same as drawn, so
       `statehash` agrees;
    2. the engine's open write handles (the log, a demo) move to the copy
       (`FS_TakeWriters`, `FS_GiveWriters`), which had discards for them;
    3. q3vk's textures are made what the copy says. The renderer keeps no
       pixels (its images name textures by number, `1024 + id`, and a map
       change or `vid_restart` reuses the numbers), so q3vk keeps the levels,
       sampler and wrap of every texture in an engine state of its own
       (`STORE`, shared `Arc` pixels, a version per texture), the gamma
       ramp too, and `q3vk::resync` deletes the GPU textures the copy does
       not name or names with other contents and makes the missing ones
       again; nothing in the renderer changes. The window, the device, the
       frame buffer, the sound device, the socket and the tty stay as they
       are; the frame buffer is made the size of the snapshot's
       (`q3vk::set_frame_size`), so a snapshot from before a window resize
       or a `vid_restart` is usable: the restore puts the picture's size
       back, and the window shows it stretched as ever;
    4. the sound mixer starts its count over from the device's position
       (`S_Resync`), and where the replay goes live the keys stay as the journal
       has them (letting them go would be an event the journal lacks);
    5. the replay goes live where asked: the journal is cut there and records
       on, as `+replay` always did. Snapshots later than the one restored
       are dropped (the time they were of is no more).
    A restore is refused while connected to a server in another process or
    serving a player in one (their clocks do not go back). `savestate NAME`
    also keeps a snapshot in memory, with the journal so far, and `loadstate
    NAME` in a running client goes back to it exactly, also forward to a state
    the ring has since replaced, writing the state's journal back; or, from a
    file of this session, to its time. A state file of another session loads
    with `+loadstate NAME` on the command line as before.
    `harness/hotreload.sh` plays q3dm0, takes a picture, goes to q3dm1 (so
    that the GPU holds other textures), rewinds 8 s, and checks that every
    replayed frame has the `statehash` it had the first time and the picture
    taken in the replayed stretch is the same picture; then `savestate` and
    `loadstate`; its rewind checks do not depend on the machine's speed (the
    rewind target and the picture's frame come from the log, and the
    replayed frame count is checked against what the engine reports), and a
    `vid_restart` between the snapshot and the rewind is covered. After 300 s of play against 3 bots (lavapipe, Xvfb),
    `rewind 10` is live again in 3.3 s (the nearest snapshot is 2.9 s of
    play away: 280 frames replayed at 12 ms), where the replay from the start
    that `+replay last +seek MS` was takes 280 s (`harness/rewind.sh`).
    Both ends of that are quiet catch-up now: 0.34 s (390 frames replayed in
    0.3 s) and 14.5 s from the start of the process, from 3.6 s and 262 s.
    A snapshot copies only what changes: the world (BSP and its lumps, the
    renderer's world and surfaces, the AAS file), the pak directory and the
    sound sample memory are `Arc`-shared (`q3core::shared::Shared`, a
    copy-on-write vector; q3vk's pixels were already), which took a snapshot
    from about 44 MB to 15 MB (3 bots, q3dm0; `rewind.sh` prints the client's
    size and the number of snapshots).
  - *Savestate.* `savestate NAME` writes `NAME-state.dat`; `+loadstate NAME`
    loads it. A file is not a memory dump (there are 40 states and no
    serde): it is the journal so far, the command line and the frame, and
    loading it into a new process is a replay, at CPU speed, that ends live.
    The files are named `NAME-journal.dat`, `NAME-journaldata.dat`,
    `NAME-state.dat` because a restricted client may read only `.cfg .menu
    .game .dm_68 .dat` from a directory.
  - *Journals go live.* `+replay NAME` (journal 2, `journal_name NAME`,
    default seek `end`) plays a journal and, at its end or at `+seek WHEN`
    (milliseconds, or `end`; cvar `journal_seek`), carries on live: the
    journal is cut there and recording resumes, the clock continues from
    where the recording stopped, and the recording's own final `quit` is not
    taken (the journal notes that it did not happen, so the longer journal
    replays whole). The first record of a journal is the command line's
    startup commands that are not `set`s (`+map q3dm1`), so a replay is told
    only `+replay NAME`. `journal_last` (default 1 for `quake3`, 0 for
    `q3ded`) journals every run not otherwise journaled as `last`: `quake3
    +replay last +seek end` replays the previous run under whatever build
    there is now and is live where it ended. `harness/hotreload.sh x64-vk`
    checks the loop on the client.
  - *Bisect.* `q3sim -bisect FRAMES ARGS_A -- ARGS_B` runs two engines in one
    process and prints the first frame whose state hash differs and the first
    field of its state dump that does (`q3sim::engine::bisect`: both
    timelines are sought to the frame after it). `harness/bisect.sh BUILD_A
    BUILD_B SCRIPT ARGS...` does the same on two builds, as two processes:
    the `statehash` streams find the frame, and `com_statehash 2` with
    `q3sim -until FRAME` prints the `statedelta` lines of it.
  - *Not covered.* A replay that catches up does not draw, so a picture
    taken by a `screenshot` in it is of the frame before, drawn again from
    the last skipped frame's commands, not of a state that never reached
    the screen; the sound device is silent during catch-up (the mixer is
    resynced at the end, as before); the ring is 16 snapshots of about 15 MB
    (the part that changes: entities, the game's and cgame's memory, the
    renderer's per-frame lists).
- **M6. The renderer as a function.** `Scene` is a serializable value and
  renderer tests replay scene streams. One representation of draw state
  (wgpu's), static world geometry in a persistent buffer, pipelines built
  at map load. Then stop unless a profile says otherwise. **Done.** The
  persistent world buffer was built and measured: no gain (the timedemo
  is bound by the QVM on a GPU and by rasterization on lavapipe, and only
  17% of its vertices were static world), so it was dropped.
- **Continuous:** de-C waves (C types inward from the edges), crate merges
  toward the target, deduplication as files are touched.
- **Deferred:** a second network protocol beside 68 (higher tick rate,
  lag compensation, run validation by re-simulation), and public CI on
  free content.

**Not worth doing:** ECS, an in-frame job system, mesh shaders, visibility
buffers, frame graphs, ray tracing, WASM modules, a QVM JIT, rollback or
lockstep netcode, dylib hot reload, rewriting botlib.

**Where this can lead:** a multiplayer engine verified field by field
against the original binary; deterministic simulation testing of real FPS
netcode; two implementations of the game rules diffed every frame under
fuzzed input; save states and rewind for unmodified 1999 mods; netcode
quality (prediction error, hit registration against ping and loss) as
numbers per commit.
