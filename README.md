# Quake III Arena: x86-64 Linux, SDL3, Vulkan and Rust

A fork of id Software's GPL release of the Quake III Arena source. It
builds one configuration:

- **x86-64 Linux** only.
- **SDL3** for the window, input and sound.
- **Vulkan** for rendering. The renderer's front end is id's C. Its OpenGL
  1.x calls go to `rust/q3vk`, which implements them on Vulkan. There is no
  OpenGL path: `r_glDriver` is always `vulkan`.
- **Rust ports** of 13 engine files, in `rust/qcommon`: md4, huffman, msg,
  cvar, cmd, unzip (with its zlib 1.1.3 inflate), files, the five `cm_*`
  collision files and `vm_interpreted`. They replace the C, which is no
  longer in `code/`.

Each port is checked against the original C in two ways:

- **Differential tests** run the C and the Rust side by side on generated
  input.
- **A comparison harness** plays the game against id's 1.32c Linux
  binaries.

## Layout

| Path | What it is |
| --- | --- |
| `code/` | The C still in the engine: client, server, renderer front end, botlib, jpeg-6, the Unix and SDL3 platform code, and the game, cgame and ui modules (built natively; the harness runs the shipped QVMs). |
| `rust/` | Cargo workspace: `qcommon` (the ports), `q3vk` (the Vulkan backend), `q3client` and `q3server` (the executables quake3 and q3ded, and the static libraries the CMake build links them from), the game module crates, `xtask` (`cargo xtask dist`), and `q3ref` (the original C, built only for the tests). |
| `upstream/` | Git submodule: id's repository at `dbe4ddb` (its last commit). This is the C the ports replace, plus everything this fork removed (the tools, other platforms, the x86 JIT). Never edit it. |
| `upstream-patches/` | The changes this fork made to the oracle's files before porting them: 64-bit fixes, the `files.c` download fix (CVE-2006-2082) and the `intptr_t` VM. `q3ref` applies them to the upstream copies. |
| `harness/` | Scripts that compare a build with id's 1.32c binaries. See `harness/README.md`. |
| `cmake/fetch-sdl3.sh` | Fetches the SDL3 source when the system has no SDL3. |

## Building

You need:

- **Toolchain:** GCC and Rust (stable, with cargo). CMake 3.20 and Ninja
  only for the CMake build or `--sdl-bundled`.
- **Headers and libraries:** the Vulkan loader and headers, the OpenGL
  headers (for the GL types only), and libclang (bindgen uses it).
- **Tools:** `glslc` (compiles q3vk's shaders) and GNU `patch` (for the
  tests).
- **SDL3:** optional. Without a system SDL3, build with `--sdl-bundled`
  (or let CMake build the source the `sdl3` crate fetches).

On Debian or Ubuntu:

    sudo apt install cmake ninja-build gcc libvulkan-dev libgl-dev \
        libclang-dev glslc patch libsdl3-dev

Clone with the submodule, then build with cargo:

    git clone --recurse-submodules <this repository>
    cd rust
    cargo build --release
    cargo xtask dist x64-vk

In an existing clone, run `git submodule update --init` first.

`cargo build --release` builds every crate (the executables are the bins
of `q3client` and `q3server`, the game modules the cdylibs of `q3game`,
`q3cgame`, `q3ui` and their `-mp` twins). `cargo xtask dist DIR` (the
alias is in `rust/.cargo/config.toml`, the task in `rust/xtask`) builds the
eight that ship and lays them out in `build/DIR` (a DIR with a `/` is a
path), as `harness/` expects:

- `build/x64-vk/quake3`, the client.
- `build/x64-vk/q3ded`, the dedicated server.
- Native game modules in `build/x64-vk/baseq3` and
  `build/x64-vk/missionpack` (`qagamex86_64.so`, `cgamex86_64.so`,
  `uix86_64.so`).

Options of `cargo xtask dist` (anything after `--` goes to `cargo build`,
e.g. `-- -j 6`):

- `--asan`: AddressSanitizer for the Rust (stable rustc's unstable
  `-Zsanitizer=address`, through `RUSTC_BOOTSTRAP=1`, with debug
  assertions and overflow checks) and AddressSanitizer plus
  UndefinedBehaviorSanitizer for the C the modules still compile, all
  linked against GCC's sanitizer runtimes:

      cargo xtask dist x64-vk-asan --asan

- `--debug`: the dev profile, which also turns on the Khronos validation
  layer by default. In any build, `+set r_vkValidation 1` turns it on.
- `--sdl-bundled`: build SDL3 from source (the version the `sdl3-sys`
  crate pins; needs CMake) and link it statically, instead of the system's
  libSDL3.

The CMake build still works the same way, until every game module is all
Rust:

    cmake -S . -B build/x64-vk -G Ninja
    ninja -C build/x64-vk

(`-DQ3_SANITIZE=ON` for the sanitizers, `-DCMAKE_BUILD_TYPE=Debug` for the
debug build, `-DQ3_SDL_BUNDLED=ON` for SDL3 from source.) It builds the
game modules that are not all Rust yet from `code/` directly, where cargo
builds each module's crate, which compiles its remaining C with `cc`.

## Running

The game needs id's data files (`baseq3/pak0.pk3` to `pak8.pk3`), which
are not part of this repository. Point `fs_basepath` at a directory
holding `baseq3/`:

    build/x64-vk/quake3 +set fs_basepath /path/to/quake3 +set fs_homepath /tmp/q3home

## Differential tests

Run from `rust/`:

    cargo test --release -p qcommon

`q3ref` copies the oracle's files from `upstream/code` into its `OUT_DIR`
and applies `upstream-patches/*.patch` in order. If a patch does not
apply, the build stops. The C is compiled with its exported names
prefixed `ref_`. The `compare_*` tests then run the C and the port on the
same generated input and compare results, buffers and state.

Each run draws new cases. To repeat a run, or to try more seeds and cases,
set these environment variables:

- `PROPTEST_RNG_SEED=<n>` fixes the seed.
- `PROPTEST_CASES=<n>` sets the number of cases.
- `VM_CASES=<n>` sets the case count for the VM tests.
- `CM_CASES=<n>` sets the case count for the collision tests.
- `VM_MALFORMED_SEED=<n>` seeds the malformed VM programs.

The collision and VM tests also read the maps and QVMs in your
`pak0.pk3`, found through `Q3H_PAKS` or the Steam install. Without it,
those cases are skipped.

To regenerate a patch after changing the oracle on purpose, diff the
upstream file against your version (`diff -u`, paths `a/code/...` and
`b/code/...`). Then confirm that the copy `q3ref` builds matches.

## Comparison harness

`harness/gate.sh BUILD` plays `four.dm_68` and compares every frame with
the reference capture (PSNR). It then runs a timedemo, loads all 36
shipped maps, and runs network play and auto-download in both directions
against id's 1.32c binaries. `harness/botmatch.sh` runs a bot match under
the sanitizers. Image runs use a private Xvfb with lavapipe, and every run
gets its own `fs_homepath`. See `harness/README.md` for the setup and the
results of each port.

## Licence

All code is under the GNU General Public License version 2 or later (see
`COPYING.txt`), except for the parts below. They come from id's release,
where `README.txt` lists them, and their notices still apply.

### IO on .zip files using portions of zlib

Ported to Rust in `rust/qcommon/src/unzip.rs` and
`rust/qcommon/src/inflate.rs`, from `code/qcommon/unzip.c`.

    Copyright (C) 1998 Gilles Vollant
    zlib is Copyright (C) 1995-1998 Jean-loup Gailly and Mark Adler

      This software is provided 'as-is', without any express or implied
      warranty.  In no event will the authors be held liable for any damages
      arising from the use of this software.

      Permission is granted to anyone to use this software for any purpose,
      including commercial applications, and to alter it and redistribute it
      freely, subject to the following restrictions:

      1. The origin of this software must not be misrepresented; you must not
         claim that you wrote the original software. If you use this software
         in a product, an acknowledgment in the product documentation would be
         appreciated but is not required.
      2. Altered source versions must be plainly marked as such, and must not be
         misrepresented as being the original software.
      3. This notice may not be removed or altered from any source distribution.

The Rust files are altered versions of this code.

### MD4 Message-Digest Algorithm

`rust/qcommon/src/md4.rs` is derived from the RSA Data Security, Inc. MD4
Message-Digest Algorithm (`code/qcommon/md4.c` in id's release). It is used
to validate pak files.

    Copyright (C) 1991-2, RSA Data Security, Inc. Created 1991. All rights reserved.

    License to copy and use this software is granted provided that it is identified
    as the "RSA Data Security, Inc. MD4 Message-Digest Algorithm" in all material
    mentioning or referencing this software or this function.
    License is also granted to make and use derivative works provided that such works
    are identified as "derived from the RSA Data Security, Inc. MD4 Message-Digest
    Algorithm" in all material mentioning or referencing the derived work.
    RSA Data Security, Inc. makes no representations concerning either the
    merchantability of this software or the suitability of this software for any
    particular purpose. It is provided "as is" without express or implied warranty
    of any kind.

### ADPCM coder/decoder

`code/client/snd_adpcm.c`.

    Copyright 1992 by Stichting Mathematisch Centrum, Amsterdam, The
    Netherlands.

                            All Rights Reserved

    Permission to use, copy, modify, and distribute this software and its
    documentation for any purpose and without fee is hereby granted,
    provided that the above copyright notice appear in all copies and that
    both that copyright notice and this permission notice appear in
    supporting documentation, and that the names of Stichting Mathematisch
    Centrum or CWI not be used in advertising or publicity pertaining to
    distribution of the software without specific, written prior permission.

    STICHTING MATHEMATISCH CENTRUM DISCLAIMS ALL WARRANTIES WITH REGARD TO
    THIS SOFTWARE, INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND
    FITNESS, IN NO EVENT SHALL STICHTING MATHEMATISCH CENTRUM BE LIABLE
    FOR ANY SPECIAL, INDIRECT OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
    WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
    ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT
    OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

### JPEG library

`code/jpeg-6`. Its `README` carries the full notice and stays with the
source. id's release made a few glue changes so the engine can use the
library. This fork removed the library files the engine does not compile
(the originals are in `upstream/code/jpeg-6`).

    Copyright (C) 1991-1995, Thomas G. Lane

This software is based in part on the work of the Independent JPEG Group.
