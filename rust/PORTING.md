# Porting the C to Rust: conventions

Every C file of the game is ported to Rust: no C remains outside
`upstream/` (id's original, a submodule) and the test oracles, and the
tree keeps no copy of id's C or headers (`code/` is gone). This file is the
rulebook for every port, by hand or by an agent. The overall
brief is `build/rust-port-brief.md` (not in git).

## What a port is

A port is **faithful**: the same behaviour as the C, function by function,
written against the C line by line so a reader can check one against the
other. It is not a redesign. Keep id's names (functions, globals, struct
fields) so the C and the Rust can be compared.

- **Where the C is defined, match it exactly**, including the odd parts:
  float arithmetic, the order of operations, signed `char`, wrap-around,
  the values left in buffers.
- **Where the C is undefined** (buffer overruns, reads past the end, use
  after free, signed overflow that `-fwrapv` does not cover, uninitialised
  reads), stop at the bound instead: clamp, refuse, or `Com_Error` as the
  nearest defined behaviour. Write down each case in the module's doc
  comment and in the port report ("found in the C").
- **unsafe is fine** at FFI seams and where the C's data structures are
  shared with code still in C (raw pointers into C structs, `static mut`
  globals). Shrink it later; don't contort a port to avoid it.

## Mechanics

- **Crates.** `rust/q3shared` has `q_shared.c` and `q_math.c` (shared by the
  engine and every game module), the printf-style call-site macros
  (`va!`, `com_printf!` ...), the `variadic!` macro, `c_ftoi`/`c_dtoi`
  and the libc declarations (`q3shared::libc`). New subsystems get their
  own crate (`rust/q3botlib`, `rust/q3game`, ...) depending on `q3shared`.
  Don't edit another port's crate or the workspace's `Cargo.toml` unless your task
  says so; the integrating session wires crates into the build.
- **Exports.** A function the remaining C calls is
  `#[no_mangle] pub unsafe extern "C" fn Name(..)` with the C's exact
  signature (`c_int` for `int` and `qboolean`, `*mut c_char` for `char *`,
  `isize` for `intptr_t`, `f32` for `float`, `*mut f32` for `vec3_t`
  parameters). Globals the C reads are `#[no_mangle] pub static mut`.
- **Structs** shared with C (or with a QVM, or on the wire, or in a file)
  are `#[repr(C)]` with the C's exact layout. Either generate them with
  bindgen from id's headers at build time, or write them by hand with a
  test that checks `size_of`/`offset_of` against the C
  (`rust/qcommon/src/struct_sizes.rs` asserts the sizes that must not
  change). The headers come from `rust/q3headers`, a build-dependency:
  `q3headers::headers(OUT_DIR)` writes every header of `upstream/code`
  with the fork's header patches from `upstream-patches/` applied, and
  bindgen's `-I` points there (see `rust/qcommon/build.rs`). Hand-written
  structs (checked by tests against the oracle's headers) are the
  long-term form.
- **printf-style calls** (`Com_Printf`, `Com_Error`, `va`, `Com_sprintf`,
  a module's `G_Printf` ...) are call-site macros:
  `com_printf!(c"%s: %i\n".as_ptr(), name, n)`. Each expands to a call of
  libc's `snprintf` (`q3shared::cfmt!`) handed to a plain function that
  formats into the C's buffer (`com_printf_fmt` ...), so glibc's formatting
  and the C's truncation stay exact. Pass `c_int` for `%i`, `f64` for
  `%f`, `*const c_char` for `%s`. Never pass a caller-supplied string as
  the format. A new printf-style function is a `fn x_fmt(.., f: Fmt)` and
  a macro, not a C variadic.
- **Defining a C variadic** (stable Rust cannot) is only for what C calls:
  id's module ABI (VM_DllSyscall) and, in test builds (`c-variadics`
  features), the names the C oracles call. `q3shared::variadic!` makes a
  naked x86-64 entry point that builds a `va_list` and calls your Rust
  function with the named arguments plus a `VaList`. See
  `rust/q3shared/src/variadic.rs`.
- **Floats.** f32 stays f32. Where the C mixes in a double (`sin`, `sqrt`,
  `atan2`, `M_PI`, a `0.5` literal, a double variable), widen to f64 at the
  same point and narrow (`as f32`) where the C stores to a float. libm
  calls are glibc's through `f64::sin` etc. `(int)x` is `q3shared::c_ftoi`
  / `c_dtoi` (x86 gives INT_MIN for NaN and out of range), never `as i32`
  (which saturates). `(unsigned char)f` is `c_ftoi(f) as u8`.
- **Integers.** C `int` arithmetic is `-fwrapv`: use `wrapping_*`. `char` is
  signed (`-fsigned-char`): read bytes as `i8`/`c_char`, so bytes from 0x80
  up are negative, as in the C. `tolower`/`toupper`/`atoi`/`atof`/`strtol`
  and printf-style formatting go through libc so they match exactly.
- **Errors.** `Com_Error(ERR_DROP, ..)` does not return: it unwinds to the
  frame with a longjmp. So **no `Mutex`, `RefCell` borrow, or other guard
  may be held across a call that can reach `Com_Error`**, and avoid owning
  heap values (Vec, Box) across such calls (they would leak). Use
  `static mut` and plain data, as the C does.
- **Formatting the output text**: keep every printed string byte for byte;
  the harness compares console logs with id's binaries.

## Building the game

From `rust/`:

    cargo build --release                  # every crate but q3ref*, into rust/target
    cargo xtask dist x64-vk                # the game, laid out in build/x64-vk
    cargo xtask dist x64-vk-asan --asan    # AddressSanitizer
    cargo xtask dist x64-vk-debug --debug  # dev profile, Khronos validation on

`rust/xtask` lists what ships (`OUTPUTS`): `quake3` and `q3ded` (the bins
of `q3client` and `q3server`; their libraries define unix_main.c's `main`
with `#[no_mangle]`, so the bins are `#![no_main]` and the libraries have
no test harness). The six game modules (`q3game`, `q3cgame`, `q3ui` and
their `-mp` twins) are rlibs linked into them (q3ded: the two games):
VM_Create runs the one for the game directory, baseq3 or missionpack,
when `vm_game`/`vm_cgame`/`vm_ui` is 0, where id dlopened
`<module>x86_64.so` (q3platform::modules, qcommon's vm.rs).
No shipped crate compiles C: only the `q3ref*` oracles do, for the
tests. Run the dist through `harness/heavy.sh` like any build. (CMake built the tree until every
module was all Rust; it is gone.)

## Checks

Each port is checked before it is committed:

1. **Differential tests**: the original C, built from `upstream/code` with
   `upstream-patches/*.patch` applied and its exported names prefixed (see
   `rust/q3ref`: `build.rs` and `src/rename.h`), runs side by side with the
   port on generated input (proptest; `PROPTEST_RNG_SEED` fixes the seed).
   Compare return values, output buffers and printed text. Internal state
   (globals, allocator layout, struct bytes) is compared only when
   `q3testkit::state::enabled()` (`Q3H_STATE=1`): that comparison finds
   the first diverging field, but breaks on any refactor of the data, so
   it is for diagnosis, not the default run.
   Where an output is deterministic, record it once from the C as a golden
   file (`q3testkit::golden!`, `tests/golden/`, `Q3H_BLESS=1` to record):
   inputs stored or generated in the test (not proptest seeds), anything
   from id's paks stored only as a digest (`golden::fnv64`), each file at
   most 1 MiB, and a re-record explained in its commit message.
   A new subsystem with lots of C may get its own oracle crate (e.g.
   `rust/q3ref-botlib`) built the same way, so ports don't collide in
   `q3ref`. The fork's changes to id's C and headers are patches in
   `upstream-patches/` (`diff -u`, paths `a/code/..` and `b/code/..`),
   applied by the oracles and `rust/q3headers`; a patch that does not
   apply stops the build. `cargo run -p q3headers -- DIR --all` writes the
   whole patched tree to `DIR/code` (the gen-types scripts read it).
   The types that cross crate boundaries are `rust/q3types`, generated
   from that tree and checked in: after a header patch, run
   `cargo xtask gen-types` (q3types' tests fail until you do, and check
   every struct's layout against the C compiler).
2. **Planted bugs**: change the port in small ways (an operator, a bound, a
   constant), one at a time, and show the tests catch each. Record caught
   out of planted, and explain any survivor (equivalent or not).
3. **Gate** (`harness/gate.sh x64-vk`) and a bot match
   (`harness/botmatch.sh`), run by the integrating session once the port is
   wired into the build.
4. **Full test run** (`harness/fulltest.sh`): `cargo test --release
   --workspace` in the long lane, after each integration and once after
   any batch of landings. land.sh tests only the crates a branch touches,
   so a test elsewhere can fail unnoticed (qcommon's compare_cmd did from
   1a163ec to bf4c84f). It writes one line to
   `build/harness-out/fulltest.txt`: `PASS|FAIL commit passed failed secs`.
   A change the port makes to id's behaviour goes into the oracle too
   (`upstream-patches/`, or the crate's `ub-patches/`), or the differential
   tests disagree: `com_hunkMegs` 128 is `upstream-patches/14`.

## Resources: the machine is the user's desktop

- Run **every** heavy job (cargo build/test/clippy, `cargo xtask dist`, game runs,
  mutant runs) through the main tree's script by absolute path,
  `/home/ed/projects/Quake-III-Arena/harness/heavy.sh` (a git worktree's
  own copy may be stale). It has two lanes, so quick jobs never queue
  behind long ones:
  - quick (the default): 3 slots, for `cargo check`, builds, differential
    tests and unit tests. Builds in `rust/target`, `rust/target-b` or
    `rust/target-c`.
  - `Q3H_LANE=long`: 2 slots (long and long-b), for planted-bug runs,
    `gate.sh`, bot matches and lockstep game runs. Builds in
    `rust/target-long` or `rust/target-long-b`. A long job is
    cut off at 60 minutes: split anything bigger.
  Each job is capped at 8 GB with no swap, all of them together at 18 GB
  in `q3heavy.slice`, and a global OOM kills heavy jobs first. Each slot
  sets its own `CARGO_TARGET_DIR`, so never hardcode `rust/target`. Game
  runs (anything that starts quake3 or q3ded) also take your lane's game
  lock (`q3-game.lock` for lane 0, `q3-game-1.lock` for the long-b slot),
  so only one runs per lane at a time: start them through the harness
  scripts or `q3h_client`/`q3h_server` in `harness/common.sh`. Those use
  your lane's UDP ports (29600–29649 lane 0, 29650–29699 lane 1). A game
  run of your own outside them (an agent's own runs) passes `+set net_port`
  in 28100–28999, never the default 27960 and never 29600–29699. Put big scratch output
  (cargo targets, copies of the tree, mutant copies) under `build/`, not
  `/tmp`, which is RAM.
  `harness/heavy.sh cargo test -j 6 --profile quick -p q3shared` (from `rust/`).
- Test in the `quick` profile (`--profile quick`): release optimisation
  with debug assertions and overflow checks, the profile land.sh tests in,
  so your runs and the landing share one build. The dev profile's tests
  run 2-5x slower; fulltest.sh and dist builds use `--release`.
- Keep one worktree for a whole task and land from it repeatedly
  (`land.sh NAME` rebases it): a new worktree starts with cold target
  directories and rebuilds the whole workspace.
- Planted bugs: about 8 to 10 per step, not per file. Aim them at the
  risky code: bounds and lengths, parsing, byte and struct layouts,
  signedness and integer widths, float operation order. Run them once per
  step after the code has settled, not after every fix, in the long lane.
  Each survivor gets a new test or is shown equivalent, in one round. The
  differential tests against the C remain the main bar.
- Planted-bug (mutant) runs happen only in an isolated copy of the tree
  or crate under `build/` (a `git worktree`, or a real copy of the crate
  and its oracle), never in the live tree or through symlinks into it.
  Other sessions build, gate and commit the live tree, and a mutant left
  there can produce a false gate result or end up in a commit.
- `cargo -j 6`, `RUST_TEST_THREADS=4`. Keep proptest generators small
  (a parallel sweep with 1.8 GB generators once crashed the desktop).
- Game runs only on Xvfb (the harness does this), never on the desktop.
  Always `+set fs_homepath <scratch dir>`. Never write to the Steam install
  or `~/.q3a`. Never commit game data, demos or id's binaries.
- No sudo. If a package is needed, stop and say which (`apt install ...`).

## Git

Commit only your own files, with `git add <paths>` (never `git add -A`):
other sessions work in the same checkout. No pushes, no branch switches,
no stash, no reset, and never touch the `upstream/` submodule.
