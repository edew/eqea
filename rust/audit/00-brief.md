# Audit brief: the Rust port of Quake III Arena

Repository: /home/ed/projects/Quake-III-Arena (branch port/x64). The Rust is in
rust/ (a cargo workspace, about 254k lines of Rust). Read rust/PORT-REPORT.md
and rust/PORTING.md first (15 minutes at most): they say how the port was done.

## How the port was made (context you need)

- Every C file of id's GPL Quake III 1.32 was translated to Rust, nearly line
  for line, and checked against id's C by differential tests: rust/q3ref*
  crates compile id's C from upstream/ (a submodule) as test oracles, and
  tests (proptest, lockstep runs comparing every syscall and struct field)
  compare C and Rust. ub-patches/ make the C's undefined behaviour match the
  port's defined choice.
- So the code is "C in Rust": `static mut` globals, raw pointers, `extern "C"`
  functions with `#[no_mangle]`, `repr(C)` structs bindgen'd or hand-copied
  from id's headers, C strings, varargs-ish syscall ABIs. About 8.5k lines
  contain `unsafe`.
- Game modules (cgame, qagame, ui; baseq3 and missionpack/Team Arena) build
  as native .so (cdylib) with id's vmMain/dllEntry C ABI; the engine also
  still runs id's QVM bytecode (pak0's vm/*.qvm) in an interpreter.

## Degrees of freedom that must be preserved

Treat these as requirements; anything that removes one of them is not
"free" and must be flagged as a trade-off, not a simplification:

1. Network protocol 68: play with and against id's 1.32c clients/servers.
2. id's data: pak0-8.pk3 (baseq3) and Team Arena's paks, maps, shaders,
   models, demos (dm_68), q3config.cfg, console commands and cvars.
3. QVM modules: the engine must keep running id's and third-party mods'
   .qvm bytecode (cgame, qagame, ui) through the VM syscall ABI.
4. Gameplay parity between native Rust modules and the QVMs (pmove and
   anything that affects prediction or demos must stay bit-for-bit where the
   QVM and native code have to agree).
5. The Vulkan renderer, SDL3 platform, Linux x86-64 (cross-platform comes
   later: don't recommend things that would block it).
6. The ability to keep checking behaviour against id's C. Note where a
   refactor would break a differential test because the test compares
   internal state (struct fields, globals) rather than behaviour (syscalls,
   outputs), and whether the test could move to the behavioural level.

Open question to report on, not decide: whether loading third-party
*native* (.so) game modules through id's C ABI is worth keeping, versus
making the engine<->native-module boundary a Rust interface (with the QVM
path kept for mods). Say what each choice would let you delete.

## What to find, for the crates assigned to you

A. Necessary complexity: what is inherent to the game or to a degree of
   freedom above. Be brief.
B. Unnecessary complexity: dead code; duplication (within and across
   crates: copied headers, q_shared/bg copies, #[path] sharing, generated
   bindings vs hand copies); transitional scaffolding from the port that no
   longer serves a purpose; C-isms with no reason left (manual string
   handling, out-params, sentinel ints, goto-shaped loops, hand-rolled
   containers, fixed arrays where size is not part of a format); unused
   features, cvars, code paths (e.g. code for platforms/hardware the port
   dropped, SMP renderer paths, GL paths Vulkan never takes); build-system
   complexity.
C. Removable without losing a degree of freedom: concrete candidates, with
   file:line, rough size in lines, and why nothing is lost.
D. Rewrites into idiomatic Rust: concrete, with file:line examples and the
   target shape (ownership, enums instead of int codes, slices instead of
   pointer+len, iterators, Result instead of Com_Error longjmp-style exits,
   CStr/[u8] instead of char*, modules instead of globals). Say which parts
   are cheap mechanical rewrites and which are deep.
E. unsafe: measure it (e.g. grep counts of `static mut`, `unsafe fn`,
   `unsafe {`, `extern "C" fn`, `*mut`/`*const`, `#[no_mangle]`,
   `transmute`, `from_raw_parts`, `addr_of_mut!`). Classify by cause:
   (1) irreducible FFI (SDL, Vulkan, libc, dlopen'd module ABI, QVM memory),
   (2) global mutable state, (3) raw pointers between engine structs,
   (4) pointer arithmetic over buffers, (5) C strings, (6) unions/transmute,
   (7) other. For each class say how it can be removed or confined (e.g.
   behind one safe wrapper module), what order, and what it costs. Estimate
   what fraction of today's unsafe would be left after each step.
F. Test coupling: which tests pin internal layout or C symbols and would
   have to change with the refactors you propose.
G. Your top recommendations, ranked by payoff over effort (at most 8), each
   with an effort estimate (S/M/L/XL) and the risk.

## Rules

- Read-only. Do not edit, commit, or create files anywhere except your one
  output file. Do NOT run cargo build, cargo test, or the game: the machine
  has a hard memory budget and other jobs use it. grep, find, wc, cargo
  metadata/tree, reading files: fine.
- Be concrete and quantitative; cite file:line. Distinguish what you checked
  from what you infer. Don't pad: a short list of real findings beats a long
  list of generic Rust advice.
- Write your full findings to your output file (markdown, sections A-G per
  crate or per crate group), then reply with a summary of at most 400 words:
  the headline numbers and your top recommendations.
