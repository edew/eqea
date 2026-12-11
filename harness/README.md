# Harness: checks against the real Quake III Arena 1.32

These scripts run a build of this tree beside id's 1.32c Linux binaries on
the Steam paks, and compare what each one does.

You need:
- id's 1.32c binaries in `build/reference/game/`. The client runs in Steam
  Linux Runtime sniper, which supplies 32-bit X11 and GL.
- The Steam paks (path in `common.sh`).
- `Xvfb`.

Every run gets a fresh `fs_homepath` under `build/harness-out/`.

## One-time setup: capture the reference

    harness/avidemo.sh ref ref-a                          # four.dm_68, 630 frames
    harness/maps.sh ref maps-ref                          # the 36 baseq3 maps
    Q3H_GAME=missionpack harness/maps.sh ref maps-ref-mp  # the 21 Team Arena maps

## Every change

    cd rust && cargo xtask dist x64-vk && cd ..
    Q3H_NATIVE="ui cgame game" harness/gate.sh x64-vk quick   # about 30 seconds

The quick gate checks the demo frames and both `net.sh` directions. Before
landing a change, run the whole gate:

    Q3H_NATIVE="ui cgame game" harness/gate.sh x64-vk         # about a minute

The whole `gate.sh` passes when all of these do:

| Check | Pass condition |
| --- | --- |
| `avidemo.sh` + `compare.sh` | Every one of the 630 demo frames is at least 50 dB PSNR against `ref-a`. |
| `timedemo.sh` | The demo reports 1260 frames. |
| `maps.sh` | All 36 maps enter the game, with warnings identical to `maps-ref`. Eight maps load at once (`Q3H_JOBS`, 1 to 10). |
| `net.sh` (×2) | Our `q3ded` takes a 1.32 client, and our client joins a 1.32 server (`sv_pure 1`). |
| `download.sh` | A pure server's mod pk3 downloads; traversal paths, non-pk3 files and id paks are refused. |

Also run these when a change touches the game, bots or memory handling:

    cd rust && cargo xtask dist x64-vk-asan --asan && cd ..
    Q3H_NATIVE="ui cgame game" harness/botmatch.sh x64-vk-asan botmatch 3
    Q3H_GAME=missionpack Q3H_NATIVE="ui cgame game" harness/maps.sh x64-vk maps-mp maps-ref-mp

And when a change must not move a pixel (a renderer refactor):

    harness/golden.sh x64-vk          # about 40 seconds

`golden.sh` saves every frame of seven scenes with all three Rust modules:
four.dm_68 as is and with `cg_shadows 2`, `r_fastsky 1`,
`r_ext_multitexture 0` and `r_vertexlight 1`; q3dm0's mirror; q3dm17 with
`r_showtris 1` and `r_shownormals 1` (maps under `fixedtime`, so they play
the same every run). It passes when every frame's SHA-256 matches
`harness/golden/SCENE.sha256`: our build is bit-identical to itself on
lavapipe. `golden.sh x64-vk record` rewrites the hashes, and keeps the
frames so a later failure can print its PSNR against them.

`botmatch.sh` plays five bots and a client to the time limit. Any ASan or
UBSan report fails it. Under `Q3H_GAME=missionpack` it plays a CTF match.

## Settings

- **`Q3H_NATIVE="ui cgame game"`** (any subset) runs our Rust modules
  instead of the paks' QVMs. Without it, our builds run the shipped QVMs,
  as 1.32 does. With `cgame` in it, the gate checks the demo twice, with the
  QVM cgame and with the Rust one, and requires the two to draw identical
  frames: the Rust cgame computes in float as the QVM does (q3lcc's double
  is a float).
- **`Q3H_GAME=missionpack`** plays Team Arena. `net.sh`, `maps.sh` and
  `botmatch.sh` support it.
- **Display:** image runs use a private Xvfb (lavapipe, with Vulkan
  validation on; any validation error fails). `Q3H_DISPLAY=host` uses the
  desktop GPU instead.
- **fps:** fps under Xvfb is noise. To measure it, use the GPU and
  alternate builds back to back. On the RX 6800 XT, 1.32 does about
  990 fps and this tree about 950.

## Why 50 dB

1.32 renders the demo bit-identically to itself, on both lavapipe and the
GPU, so the noise floor is zero. Changing the rasterizer gives 41.3 dB, and
`r_gamma 1.02` gives 38.1 dB. 50 dB fails both, and passes a few pixels
that are off by a few levels.
