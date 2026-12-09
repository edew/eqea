# Audit 2: renderer group (q3renderer, q3vk, q3jpeg)

Scope: rust/q3renderer (src 32.6k lines, of which types.rs 8,028 and protos.rs 4,368 are bindgen output; 20,156 lines of hand-ported tr_*.rs + shared.rs), rust/q3vk (4.0k), rust/q3jpeg (14.9k src). I also read the glue that the GL layering runs through, which lives in q3sdl: linux_qgl.rs (4,588 lines) and sdl_glimp.rs. This audit was read-only: grep/wc/reading, no builds. "Checked" means I read the code or counted it. "Inferred" is labelled as such.

## Headline numbers (checked)

| | q3renderer (tr_*.rs+shared.rs) | q3vk | q3jpeg |
|---|---|---|---|
| lines | 20,156 (+12,396 generated) | 4,004 | 14,936 |
| fns / of which `unsafe fn` | 439 / 407 (93%) | 164 / 47 (29%) | 287 / 272 (95%) |
| `static mut` | 183 (+482 extern decls in protos.rs) | 1 (an UnsafeCell singleton) | 1 |
| `#[no_mangle]` | 362 | 6 | 85 |
| `extern "C" fn` defs | 243 | 78 (69 GL entry points) | 204 |
| `*mut` / `*const` | 906 / 211 | 9 / 115 | 364 / 33 |
| `.add(` / `.offset(` | 534 / 210 | 23 / 0 | 259 / 185 |
| `addr_of_mut!` | 213 | 0 | 0 |
| `transmute` | 2 (surface table) | 2 | 0 |
| lines containing `unsafe` | 433 (1,060 incl. generated) | 59 | 281 |

"Lines containing unsafe" undercounts badly. Nearly every renderer and jpeg function is an `unsafe fn`, so in effect the whole body of both crates is unsafe context.

Other counts for the renderer (checked): 311 `qgl!` call sites, covering 65 distinct GL functions. linux_qgl.rs declares 347 qgl pointers. There are 155 cvar derefs `(*r_x).`, 94 `static mut r_*: *mut cvar_t`, 68 `ri_error!` (longjmp) sites, 200 `ri_printf!` varargs calls, and uses of the globals: `tr.` 591, `tess.` 519, `backEnd.` 257, `glConfig.` 99, `glState.` 28.

---

## A. Necessary complexity (brief)

- **Formats and the QVM ABI.** BSP/MD3/MD4/skin/shader-script/TGA/JPG/PCX/BMP loaders, and the `refEntity_t`, `refdef_t`, `polyVert_t`, `glconfig_t` and `fontInfo_t` layouts: cgame and ui hand these structs across the syscall ABI (DoF 2, 3). `glconfig_t` goes to QVMs through trap_GetGlconfig, so its fields stay even where the renderer stops reading them (`hardwareType`, `driverType`, `deviceSupportsGamma`, `smpActive`).
- **Shader semantics.** Shader-script semantics: stage collapse, deforms, tcMods, waveforms, fog, dlights, sky, flares, portals/mirrors, stencil shadows, curved-surface subdivision and LOD. All of it shows in the pixels the 50 dB gate measures.
- **CPU image processing.** Pixel output depends on the CPU-side image work: gamma baked into textures, picmip, R_MipMap/R_MipMap2, resampling, light scaling.
- **The draw-surface sort key.** Its bit packing (QSORT_SHADERNUM_SHIFT 17, MAX_SHADERS 16384, MAX_DRAWSURFS 0x10000) bounds some caps.
- **GL 1.x semantics q3vk must keep for pixel parity.** GL_CLAMP emulated as CLAMP_TO_BORDER plus `textureGrad` (fixed.frag), texenv MODULATE/REPLACE/DECAL/ADD, the alpha test, ubyte→float colour exactly as `b/255` (gl.rs:267 `UBYTE_FLOAT`), z-range mapping (FLAG_ZHALF), and clip plane 0. Any replacement of the GL layer has to keep all of these. They live in q3vk/shaders and in `Gl::draw_state`, which is small.
- **jpeg-6's baseline decoder with the float IDCT.** Id's JPEGs must decode pixel-exact (the decision rule, see the q3jpeg section).

## B. Unnecessary complexity

### B1. The GL emulation layering (the biggest item)

The path for one draw today (checked):

1. renderer `qgl!(qglDrawElements(..))` (tr_shade.rs:170)
2. then a `static mut qglDrawElements: Option<fn>` in q3sdl/linux_qgl.rs, filled by QGL_Init from `qvk_get_proc_address` (q3vk/lib.rs:111, gl.rs:1484–1567 name match), or a `log*` wrapper when r_logFile is set
3. then q3vk `gl_draw_elements`, which runs `with_gl!` (a global `UnsafeCell<Option<Gl>>`, gl.rs:415–422)
4. then `Gl::draw_elements` (gl.rs:890). It scans the indices for min and max, then `fetch_range` (gl.rs:623) converts the client arrays (`tess.xyz` vec4, `tess.svars.colors` u8×4, two texcoord arrays) into 52-byte `Vertex`es. It assembles triangles and builds a `DrawState` from roughly 40 fields of mirrored GL state (gl.rs:668–800).
5. then `Vk::draw` (vk.rs:1731), which uses a pipeline cache keyed by `PipeKey`.

Fixed-function GL state is tracked three times:
- the renderer's own cache: `glState.glStateBits`, `currenttextures`, `faceCulling` (GL_State tr_backend.rs:177–297, GL_Cull 120–146, GL_TexEnv 152–168, GL_Bind/SelectTexture 36–117)
- q3vk's `Gl` struct, which mirrors GL (gl.rs:354–413)
- vk.rs's `PipeKey` plus push constants

In practice, `GLS_*` state bits and the shader stage map almost 1:1 onto `PipeKey`, `Push.flags` and two texture slots.

Weight of the layer (checked line counts):

| piece | lines | what it is |
|---|---|---|
| q3sdl/src/linux_qgl.rs | 4,588 | 347 pointers, 347 `log*` wrappers, QGL_Init/Shutdown/EnableLogging tables. The renderer calls 65 of the 347. |
| q3renderer/src/protos.rs qgl decls | ~1,478 | 341 `static mut qgl*` extern decls |
| q3renderer/src/types.rs GL consts | 792 consts | gl.h / qgl.h `GL_*` |
| q3vk/src/gl.rs | 1,582 | GL 1.x state machine, matrix stacks, immediate mode, primitive assembly (quads/strips/fans/polygon/line loop), GL names in a HashMap, glGetError/GetString/GetIntegerv, fallback no-op for every other `gl*` name (gl.rs:1550–1563). The fallback exists only because QGL_Init resolves all 347. |
| renderer GL glue | ~400 | GL_State/GL_Cull/GL_TexEnv/GL_Bind/SelectTexture, GL_SetDefaultState (tr_init.rs:851–890), InitOpenGL (257–298), GfxInfo_f (897–982), internal-format choice (tr_image.rs:735–752) |

Of this, about 7k lines exist only to put an OpenGL-shaped seam between a renderer and a backend that are both in this repo and statically linked.

### B2. Renderer paths Vulkan never takes (checked unless marked)

| path | where | size | reachable in the shipped game? |
|---|---|---|---|
| SMP render thread | tr_cmds.rs:101–125, 148–163, 175–180, 194–205; tr_backend.rs:1006–1010, 1039–1055 (RB_RenderThread); tr_scene.rs:32–41 (R_ToggleSmpFrame); tr_init.rs:1211–1220 (backEndData[1]); `dlightBits[smpFrame]` tr_light.rs:85–89; tr_main.rs:744; tr_shader.rs:2200; r_smp/r_showSmp; c_blockedOn*; renderThreadActive; q3sdl GLimp_SpawnRenderThread/Sleep/Wake (sdl_glimp.rs:440–454) | ~130 lines | Thread: never (GLimp_SpawnRenderThread returns false). But `r_smp 1` in a q3config.cfg still allocates backEndData[1] and alternates `smpFrame`, with identical output. R_SyncRenderThread is **not** dead: it flushes queued commands. Keep it, renamed to a flush. |
| Hardware-type branches | GLHW_RAGEPRO tr_scene.rs:124, tr_init.rs:970; RIVA128 tr_scene.rs:216, tr_init.rs:973; PERMEDIA2 tr_scene.rs:216,320, tr_bsp.rs:206,340, tr_shade.rs:838, tr_shader.rs:1939, tr_init.rs:967; 3DFX tr_image.rs:213; GLDRV_VOODOO tr_shader.rs:1478 | 12 sites, ~40 lines | Never: sdl_glimp.rs:357–358 sets GLDRV_ICD/GLHW_GENERIC unconditionally |
| Hardware gamma ramp | `deviceSupportsGamma != 0` branches tr_image.rs:412–450, 2238–2240; tr_init.rs:475, 507, 709, 928 | ~30 lines | Never: sdl_glimp.rs:389 sets it to 0, and GLimp_SetGamma is a no-op (sdl_glimp.rs:428). Consequence (worth knowing): R_SetColorMappings forces `tr.overbrightBits = 0` (tr_image.rs:2173). The port never renders overbright, and r_gamma is baked into textures, so it only applies after vid_restart. |
| S3TC / r_texturebits internal formats | tr_image.rs:735–752 | ~20 lines | Reachable by cvar, but q3vk stores every texture as RGBA8 and uses the internal format only for `has_alpha` (gl.rs:1010–1013). The selected format is printed by imagelist, and that print is the only visible effect. |
| r_primitives 1/3 strip paths | tr_shade.rs:27–190 (R_ArrayElementDiscrete, R_DrawStripElements, R_DrawElements dispatch) | ~165 lines | Only with `r_primitives 1/3`, or `r_ext_compiled_vertex_array 0` (sdl_glimp.rs:294). q3vk turns them back into triangle lists anyway. |
| Compiled vertex arrays | 5 `qglLockArraysEXT.is_some()` checks; q3vk stores `locked` but never reads it (gl.rs:369, 1475, 1478) | ~15 lines | The only effect is choosing r_primitives' default |
| No-multitexture fallback | tr_shader.rs collapse check; DrawMultitextured gating | small | `r_ext_multitexture 0` only. The multi-pass path that remains is needed for uncollapsed stages anyway. |
| SF_DISPLAY_LIST | tr_surface.rs:924–928, 954 (qglCallList) | ~8 lines | Never: no loader creates one (dead in id's C too) |
| r_glDriver | tr_init.rs:1000; sdl_glimp.rs:331–336 | ~10 lines | The value is ignored with a message. Keep the cvar (id configs set it). |
| r_logFile GL call log | linux_qgl.rs log* wrappers + QGL_EnableLogging; 18 GLimp_LogComment calls | ~2.5k lines in q3sdl | Debug feature. Reachable, but could be about 50 lines in a Rust draw API. |
| Unused libc decls | shared.rs: `qsort`, `strtod`, `fopen`, `fclose` (0 uses) | ~12 lines | dead |
| MD4 models | tr_model.rs:390–560 (R_LoadMD4, 171 lines), tr_animation.rs (142) | ~310 | Id's data has none (inferred, since 1.32's MD4 support is unfinished). It is still a format the loader accepts, so removing it is a small compatibility trade-off, not free. |

Total really unreachable in the renderer: about 250–300 lines. Reachable only through legacy cvars (r_primitives, r_ext_*, r_texturebits, r_smp): about 250 lines more. So the renderer itself carries little dead code. The waste is in the GL seam (B1) and in the tests that cover these paths (F).

### B3. Duplication

- **The protos.rs extern-declaration pattern (checked).** Each module calls the others through bindgen'd `extern "C"` declarations of the C headers, not through Rust paths. protos.rs declares 627 fns and 482 statics:
  - 145 of the fns are defined in this crate and reached by symbol name (128 of them used from more than one module)
  - 81 are external (q_shared, GLimp_*, jpeg_*)
  - 401 are never used

  This is more than duplication: **the compiler does not check a call against the definition's signature**. A drifted Rust definition is ABI-level UB that no lint catches. The only safety net is that both sides were generated or ported from the same header.
- **jpeg structs are defined twice.** In q3renderer/src/types.rs (about 1.8k lines: lines 1203ff and about 6051–7940, generated from jpeglib.h with JPEG_INTERNALS) and in q3jpeg/src/jpeglib.rs (910 lines). The renderer builds a `jpeg_decompress_struct` from its own copy and passes it to q3jpeg's functions by symbol. Nothing but two separate layout tests ties the two copies together.
- **`refimport_t`/`refexport_t`** are in q3renderer/types.rs, q3cl/src/types.rs, q3jpeg/src/lib.rs:56 (a hand copy with untyped slots) and q3sdl's build-time bindgen. `refEntity_t`, `refdef_t` and `polyVert_t` are in q3renderer, q3cl, q3ui/tr_types_h.rs and q3cgame/tr_types_h.rs.
- **q_shared macros as raw-pointer fns.** VectorMA and the rest are in q3renderer/shared.rs (`impl Fp` raw-pointer args, all `unsafe fn`), q3cl/shared.rs, q3botlib/shared.rs and q3bg/q_shared_h.rs.
- **Hidden link-time dependencies.** q3jpeg needs the renderer's `ri` (`extern static ri`, q3jpeg/src/lib.rs:89). The renderer needs `jpeg_*`, the `qgl*` pointers from q3sdl and `GLimp_*` from q3sdl. q3sdl needs the renderer's `glConfig`, `glState`, `ri` and 10 `r_*` cvars (q3sdl/src/engine.rs:40–54). None of these edges is in Cargo.toml: q3renderer depends only on q3shared. They resolve in the final link through q3client.

### B4. Transitional scaffolding

- q3renderer/gen-types: a separate cargo project with its own Cargo.lock (212 lines) and a bindgen dependency. PORT-REPORT says it has not been rerun since code/ moved. It is needed only while types.rs mirrors the C headers.
- The comment in lib.rs:1–14 about C "not yet ported" linking against the crate is out of date. Every module's `#[no_mangle]` exists for that now-finished coexistence, and for the tests' symbol access.
- q3vk/build.rs needs `glslc` on PATH at build time for two 100-line shaders. That is friction for cross-platform builds (DoF 5). The fix is to check in the .spv, or compile with naga/shaderc as a build dependency.

### B5. C-isms with no reason left (examples, checked)

- **Command queue.** A byte stream of C structs with alignment padding: R_GetCommandBuffer at tr_cmds.rs:221, the dispatch on `*(data as *const c_int)` at tr_backend.rs:1012–1028, and the const-assert on alignment at tr_cmds.rs:207. It exists for the SMP thread. The target is `Vec<RenderCommand>`, an enum.
- **Surface polymorphism.** `drawSurf.surface` points at a `surfaceType_t` tag that is the first field of `srfSurfaceFace_t`, `srfGridMesh_t` and the others. It dispatches through `rb_surfaceTable` of transmuted fn pointers (tr_surface.rs:933–956, called at tr_backend.rs:418 and tr_main.rs:753). The target is `enum Surface { Face(..), Grid(..), .. }`.
- **Cvars.** 94 `static mut r_x: *mut cvar_t`, read 155 times as `(*r_x).integer`. The target is a `Cvars` struct of typed handles.
- **Errors.** 68 `ri_error!` sites longjmp through Rust frames (qcommon/src/abortframe.rs). This blocks owned types: a `Vec`/`Box` live across a ri.Error leaks, and per Rust's rules longjmp over frames with destructors is UB. So Result-based errors are a **prerequisite** for any ownership refactor.
- **Fixed arrays and scratch buffers.** Fixed arrays that are not formats: `tr.images[2048]`, `tr.models[1024]`, `tr.skins[1024]`, `tr.lightmaps[256]`, scratch statics `lightmap_image` (tr_bsp.rs:178), `parse_mesh_points` (tr_bsp.rs:435), `edgeDefs` (tr_shadows.rs:20), and the `com_token` copy (tr_image.rs:2295). The caps are visible behaviour (error messages), so a rewrite keeps them as limits, not storage.
- **Strings and parsing.** C strings: 186 `c_char` lines, 122 strcpy/Q_stricmp/Com_sprintf/va-style calls, and 43 COM_ParseExt calls in the shader parser (tr_shader.rs, 2,635 lines).

---

## C. Removable without losing a degree of freedom (concrete)

| # | candidate | where | ~lines | why nothing is lost |
|---|---|---|---|---|
| C1 | linux_qgl.rs pointer table → direct calls into q3vk, with a `Gl` trait of the 65 functions the renderer uses | q3sdl/src/linux_qgl.rs; protos.rs qgl decls; gl.rs:1484–1563; q3vk lib.rs `qvk_get_proc_address` | −5.5k to −6k | Renderer and backend are statically linked. Nothing outside calls qgl. r_logFile stays as a logging impl of the trait (about 100 lines). |
| C2 | Hardware-type and hardware-gamma branches | B2 table | −70 | Constant inputs in production. glConfig fields stay for the QVM ABI. |
| C3 | SMP thread machinery (keep the flush) | B2 table | −130 | No thread can exist. r_smp stays registered (configs set it) but becomes a no-op. |
| C4 | SF_DISPLAY_LIST, unused libc decls, q3vk `locked` | tr_surface.rs:924–928, 954; shared.rs; gl.rs:369, 1475–1478 | −25 | unreachable |
| C5 | 401 unused protos fn decls, and protos/types for renderer-internal items (use Rust paths) | protos.rs | −2.5k to −3.5k | Pure declarations. The compiler starts checking signatures. Tests that call renderer fns already use Rust paths (tests/common/state.rs:57–63). |
| C6 | jpeg structs in renderer types.rs → `use q3jpeg::jpeglib::*` | types.rs ~6051–7940 | −1.8k | One definition instead of two |
| C7 | Unreachable jpeg encoder features: progressive (jcphuff.rs 825), transcoding (jctrans.rs 380, jdtrans.rs 114), scan scripts (jcparam.rs jpeg_simple_progression and fill_*: ~180), entropy optimisation (jchuff.rs gather, htest_one_block, jpeg_gen_optimal_table, finish_pass_gather: ~313), input smoothing (jcsample.rs ~212), the multi-pass coefficient controller (jccoefct.rs ~185), virtual arrays (jmemmgr.rs ~450) | q3jpeg | −2.6k | SaveJPG (tr_image.rs:1790ff) uses set_defaults + set_quality + baseline only. These are reachable only from compare_encode's option sweep. |
| C8 | r_primitives 1/3 strip emitters, once the GL seam is gone | tr_shade.rs:27–150 | −120 | They feed GL immediate mode, which q3vk re-assembles into lists. Visible output does not change; r_primitives stays as a cvar. Trade-off: `r_primitives 3`'s per-vertex path disappears. It is a debugging knob. |
| C9 | gen-types project, after C5/C6 make types.rs hand-owned | q3renderer/gen-types | −380 + Cargo.lock | Only regenerates layouts |

Not free (trade-offs to flag): MD4 support (~310 lines; id's data does not use it, but it is a format the loader accepts), and r_ext_multitexture 0 or r_vertexLight. Keep r_vertexLight in any case: the q3_ui Graphics menu sets it.

---

## D. Rewrites into idiomatic Rust

### D1. Renderer → Vulkan directly, or through a small Rust rendering API (the main question)

Target shape. Keep vk.rs. Replace gl.rs and the qgl seam with a renderer-facing API of about 300–400 lines:

```text
trait Backend {
  fn upload_texture(&mut self, id: ImageId, levels: &[Level], sampler: SamplerKey, has_alpha: bool);
  fn draw(&mut self, st: &DrawState, verts: &[Vertex], idx: &[u32]);
  fn clear(..); fn read(..) -> Vec<u8>; fn swap(&mut self);
}
```

The renderer builds `DrawState` directly:
- **Pipeline key:** `GL_State`'s GLS_* bits map onto PipeKey (blend, depth func/write, polygon line, alpha func).
- **Push constants:** `Push.mvp` comes from `backEnd.or.modelMatrix × viewParms.projectionMatrix`, replacing qglLoadMatrixf, glOrtho and the matrix stacks.
- **Texture units:** texenv and clamp bits go into `Push.flags` per unit.
- **Viewport and depth range:** taken from viewParms and the weapon depth hack (14 `qglDepthRange` sites become a field).
- **Geometry:** RB_EndSurface hands `tess` slices. The 13 qglBegin/End sites (sky, flares, beams, shadow volumes, showtris, StretchRaw, ShowImages) push into a small `Vec<Vertex>`.

What it removes:
- q3sdl/linux_qgl.rs (4,588 lines)
- most of q3vk/gl.rs (1,582 → ~400)
- protos.rs qgl decls (~1,478)
- 792 GL_ consts
- the renderer's GL glue (~400)
- the r_primitives strip code (~165)

That is roughly **−8k lines**, and the unsafe for raw client-array pointers in q3vk (gl.rs's 108 raw-pointer lines) goes too.

Pixel risk against the 50 dB gate: **none if done as a stream-equivalence refactor.** Today's PSNR (51.437 dB min) is a property of what reaches `Vk::draw`. If the new path produces the same `(DrawState, vertices, indices)` stream, the frames are bit-identical to today's. That is testable exactly, with no GPU needed: record the stream from the old and new paths on compare_maps' scenes. The fidelity details to carry over exactly:
- colours `b/255` through `UBYTE_FLOAT` (or a UNORM vertex attribute, which Vulkan also defines as `c/255`; verify bit-equality first)
- the GL_CLAMP emulation
- FLAG_ZHALF
- the clip plane transformed by the modelview (gl.rs `plane_times`)
- GL's bottom-left y flip (negative-height viewport, gl.rs:777–785)
- the scissor y flip

Optional extra, not part of parity: the dead hardware-gamma path could become real. A 256-entry LUT applied in the swap blit (vk.rs `swap`) would restore r_overBrightBits and live r_gamma exactly as a hardware ramp does. That changes pixels against whatever "ref-a" was captured with, so it needs a separate decision.

Performance: the port is within ~4% of id's C on GL (PORT-REPORT). A direct path also removes the per-stage re-conversion of `tess.xyz` in `fetch_range`, because positions are re-read for every pass of a multi-stage shader (inferred gain, not measured).

### D2. Other rewrites

| rewrite | example | target | cost |
|---|---|---|---|
| intra-crate calls through Rust paths | every module `use crate::shared::*` → `protos::*` | `use crate::tr_shader::R_FindShader`; drop `#[no_mangle]` except GetRefAPI and test-visible symbols | **cheap, mechanical** (M) |
| errors → Result | 68 `ri_error!`, e.g. tr_bsp.rs (24), tr_image.rs (14) | `Result<_, RendererError>` inside; convert to Com_Error only in the RE_* exports | M. **Prerequisite** for owned types (longjmp) |
| render command queue | tr_cmds.rs:221, tr_backend.rs:1003–1030 | `Vec<RenderCommand>` enum; RE_* push, RB executes | cheap (S–M) once SMP is gone |
| surface dispatch | tr_surface.rs:943, tagged `*mut surfaceType_t` | `enum Surface` and a `match` | M (touches bsp, models, flares, marks) |
| cvars | 94 `static mut *mut cvar_t` | `struct Cvars { picmip: CvarRef, .. }` with typed getters | cheap |
| globals → one `Renderer` struct | `tr`, `backEnd`, `glState`, `glConfig`, `tess`, `s_worldData`, per-module statics (183) | `struct Renderer { tr, backend, tess, world, cvars, images, shaders }`, passed as `&mut` or reached through one accessor | L. Tests and q3sdl read `glConfig`/`tr`/`tess` by symbol. |
| hunk/zone → owned storage | 27 `ri!(Hunk_Alloc)` (11 in tr_bsp), 10 temp-memory pairs, 9 `ri!(Malloc)` | `World` as a struct of `Vec`s dropped at RE_Shutdown/BeginRegistration (the same lifecycle the hunk marks give); `Vec<u8>` for temp images; `images: Vec<Image>`, `shaders: Vec<Shader>` with `ImageId(u16)`/`ShaderId(u16)` | L–XL. Hunk usage numbers (meminfo) change and only go down. com_hunkMegs fit only improves. |
| pointer graph → indices | `*mut shader_t` in msurface_t/drawSurf_t, `*mut image_t` in stages, mnode_t parent/children, 906 `*mut` | arenas + typed ids; BSP lumps as slices from `&[u8]` with bounds | **deep** (XL). The core of the safety gain. |
| shader text parsing | tr_shader.rs: 43 COM_ParseExt, char* hash of shader text | tokenizer over `&[u8]` returning `&str`; `HashMap<String, Range>` | M–L |
| vector math | shared.rs `unsafe fn VectorMA(impl Fp …)` | `[f32;3]` by value, or a shared `Vec3` in q3shared (also dedupes q3cl/q3botlib/q3bg) | cheap, but **must keep f32/f64 widening order**: shared.rs:6–14 lists the rules |

### q3jpeg: could it be a well-known pure-Rust crate?

What id's data actually exercises (checked in code):
- **Sequential Huffman only.** Progressive and multi-scan files are `JERR_NOT_COMPILED` (jdapistd.rs:14–16, 49, 75; jdcoefct.rs:254; jdmaster.rs:251–313), and SOF3/5/6/7/11/13/14/15 are rejected (jdmarker.rs:912–922). So all 1,132 shipped JPEGs are baseline or extended sequential, single-scan.
- **Float IDCT only** (`jidctflt.rs`; JDCT_DEFAULT and JDCT_FASTEST are JDCT_FLOAT, lib.rs:8–12).
- **Fancy upsampling** (jdsample.rs:333 h2v1_fancy, 387 h2v2_fancy, plus int/fullsize). There is no merged upsampling or IDCT scaling.
- **YCbCr→RGB through jdcolor's integer tables**, RGBX output.
- **Grayscale is supported.**

Measured (PORT-REPORT step 5; q3jpeg/tests/crate_compare.rs), over all 1,132 JPEGs:
- jpeg-decoder 0.3: 5 exact, 21.7% of pixels differ, max 3
- zune-jpeg 0.4: 5 exact, 35.3% differ, max 93

Why (inferred): both crates use integer IDCTs (jpeg-decoder's is stb-derived). Neither offers a float AAN IDCT, so **pixel-exactness through either crate is not plausible**. The decision "only if pixel-exact" therefore rules both out. jpeg-decoder's ≤3 error would probably pass 50 dB (a rough estimate puts per-texture PSNR around 53 dB), but that does not meet the rule.

What *is* plausible: a small, safe, idiomatic Rust baseline decoder that copies jpeg-6's arithmetic, including:
- the float dequant table built as in jddctmgr (double product, stored as float)
- jidctflt's operation order with truncating `(int)` casts
- the fancy-upsampling formulas and edge handling
- the jdcolor tables

Rust does not contract to FMA, so f32 results are reproducible. That makes pixel-exactness **plausible**, and it can be checked against the existing oracle on all 1,132 files plus the option proptests (compare_decode). Estimated size: 1.2–1.8k lines, replacing about 6.1k decoder lines plus about 3k common lines (jmemmgr, jerror, jutils, jpeglib.rs, the lib.rs method-table macros).

For encoding, SaveJPG (the `screenshotJPEG` path) has no pixel-exact requirement against 1.32 from any DoF: screenshot bytes are not id data. So the about 6.7k encoder lines could become a maintained crate such as jpeg-encoder, or at minimum shrink by C7. **Flag for the caller:** the existing decision rule covered only decoding.

Trade-off of the own-decoder route: compare_corrupt (identical warnings, allocations and cinfo fields on 4,082 corrupt inputs) can no longer hold. Corrupt-input behaviour would be "error, no crash" rather than jpeg-6-identical. No DoF covers corrupt JPEGs, but a third-party map with a JPEG that jpeg-6 accepts with warnings must still load. Keep a corpus test for "decodes iff jpeg-6 decodes".

---

## E. unsafe: classes, removal order, cost

Classification for q3renderer (inferred from the counts above and from reading):

| class | evidence | share of the renderer's unsafe (rough) | removal |
|---|---|---|---|
| (1) irreducible FFI | QVM-provided pointers at RE_AddRefEntityToScene/AddPolyToScene/RenderScene (~10 sites); none in the renderer touch Vulkan | <3% | Confine to the RE_* boundary: copy into owned values once |
| (2) global mutable state | 183 `static mut` + 482 extern statics; `tr`/`tess`/`backEnd` (1,367 uses) | ~35% (it is why nearly every fn is `unsafe fn`) | Renderer struct (D2) |
| (3) raw pointers between engine structs | shader/image/model/surface/node pointers; 906 `*mut` | ~30% | Arenas + ids (XL) |
| (4) pointer arithmetic over buffers | 744 `.add`/`.offset` (BSP lumps, images, tess) | ~15% | Slices, `chunks_exact`, bytemuck-style lump readers |
| (5) C strings | 186 c_char lines, 200 varargs printf, shader parser | ~10% | `&str`/`[u8]`; a `ri_printf!` → `format!` adapter at the boundary |
| (6) unions/transmute | surface fn table (2 transmutes), command byte stream casts | ~3% | enums |
| (7) other | longjmp errors, the qgl Option-pointer calls (311) | ~5% | Result; the direct API (D1) |

**q3vk.** Class (1) is ash/Vulkan (vk.rs, 32 unsafe lines), which is legitimate and already confined. gl.rs's raw-pointer reads of client arrays (108 raw-pointer lines) are class (4) and go away with D1. One `UnsafeCell` singleton (gl.rs:415) becomes an owned `Backend` held by the renderer.

**q3jpeg.** Effectively 100% class (3)/(4)/(6): method tables of `Option<extern "C" fn>` (48 in jpeglib.rs), `alloc_small` pool pointers, and sample-row pointer arrays. Confining it in place is not worthwhile. The safe-decoder rewrite (above) removes all of it, leaving a safe `decode(&[u8]) -> Result<Image>`.

Removal order and what remains (fraction of today's renderer `unsafe fn`s still needing `unsafe`; rough estimates):
1. Result errors + Rust-path calls (D2 rows 1–2): ~95% left. These enable everything else. (M)
2. GL seam → direct API (D1): ~85% left. It removes class (7) and q3vk's class (4) entirely. (L)
3. Globals → `Renderer` struct, cvars struct, command enum: ~55% left. (L)
4. BSP/model/image loaders onto slices (class 4): ~35% left. (L)
5. Pointer graph → arenas/ids, surface enum (class 3/6): ~10% left. (XL)
6. Strings/parsing (class 5): ~3% left (the QVM boundary and FFI). (M–L)

For the crate group as a whole, replacing q3jpeg's decoder removes about 270 unsafe fns at once (M–L). That is the best unsafe-per-effort step available.

---

## F. Test coupling

| test | what it pins | survives which refactor |
|---|---|---|
| q3renderer tests (compare_maps 19, compare_shader 25, compare_synth 15, compare_image 16, compare_bsp 14, compare_api 10, compare_misc 6, compare_flares, compare_init) | The **GL call stream**, line for line against the C oracle, through the recording qgl in q3ref-renderer/src/support.c. That is behavioural, at the GL level. | Survives C5, C2–C4 (minus the variant tests), and errors/globals refactors that keep the call order. **Breaks with D1**: the Rust side stops emitting GL calls. |
| tests/common/state.rs `compare_state` (used by compare_bsp ×6, compare_image ×14, compare_shader ×7) | **Hunks compared word for word**, `tr` and `*tr.world` field for field, temp-block and malloc counts. That is internal layout and allocation order. | Breaks with any hunk→owned storage, struct or arena change. It should move to behavioural checks: handles returned, prints, and the draw stream. |
| q3ref-renderer/tests/oracle_smoke.rs + src/layout.c | sizes and offsets of trGlobals_t, backEndState_t, shaderCommands_t, shader_t, image_t, world_t, … | Only the QVM-ABI structs (refdef_t, refEntity_t, polyVert_t, glconfig_t, fontInfo_t) need it. Drop the rest when the internal structs stop being C-shaped. |
| tests' `extern` access to `glConfig`, `glState`, `backEnd`, `tess`, `tr` (tests/common/mod.rs:34–41), and to `ref_RB_StageIterator*` by address (state.rs:50–53, 224–227) | C symbol names and fn-pointer identity | Breaks with the globals → struct refactor; replace with accessor functions |
| variant tests for dead paths: compare_bsp.rs:115, 128, 133 (deviceSupportsGamma, permedia2, riva128); compare_image.rs:505–554 (S3TC, Rage Pro, hardware gamma); compare_maps.rs:379–382, 444–447, 866, 924–933 (no multitexture/CVA/env-add, r_primitives 1/2/3/−1, permedia2, ragepro, overbright with hardware gamma); compare_misc.rs:31–134 (SMP), 243 | the hardware/SMP paths of B2 | Delete them together with C2/C3/C8 |
| q3jpeg/tests/layout.rs (329 fields), compare_corrupt (allocations, cinfo fields, messages) | internal layout and error-manager behaviour | Deleted by the decoder rewrite |
| q3jpeg compare_decode / compare_encode | pixels / bytes | Decode: keep as the pixel-exact acceptance test for a new decoder. Encode: drop if the encoder becomes a crate. |

**How to keep C-vs-Rust checking through D1.** Split q3vk's gl.rs so that it translates GL calls into a `(DrawState, verts, idx)` sink without owning a `Vk`. In the tests, feed the C oracle's qgl calls through that translator and compare its draw stream with the new Rust renderer's direct draw stream. The differential test then survives at the draw level, which is closer to pixels than GL calls are and stricter than the PSNR gate. Intermediate step (C1 only): implement the `Gl` trait in the tests by forwarding to support.c's `rec_*` recorder. The GL-log tests then stay unchanged through C1.

---

## G. Top recommendations (ranked by payoff over effort)

1. **Delete the qgl pointer seam (C1): call q3vk through a Rust `Gl` trait of the 65 used functions; r_logFile becomes a logging impl.** About −6k lines (linux_qgl.rs, qgl decls, gl.rs's name table and no-op fallback). Tests: forward the trait to the existing recorder, so GL-log tests are unchanged. Effort **M**, risk low (identical call stream).
2. **Rust-path calls instead of protos.rs externs (C5) and one jpeg struct definition (C6).** About −4k to −5k generated lines, and the compiler starts checking signatures, which closes a silent-UB hole. Effort **M** (mechanical), risk low; keep `#[no_mangle]` only on GetRefAPI and the symbols tests and q3sdl need.
3. **Remove never-taken hardware/SMP/gamma/display-list paths plus their variant tests (C2–C4), and the unreachable jpeg encoder features (C7).** About −2.9k lines of source plus about 15 tests. Effort **S**, risk very low (constant inputs; keep the cvars registered).
4. **Errors → Result inside the renderer, the command queue → enum, cvars → struct.** This unblocks all ownership work; longjmp over owned values is otherwise UB. Effort **M**, risk low to medium (Com_Error semantics at the RE_* boundary must stay).
5. **A safe baseline JPEG decoder that copies jpeg-6's float IDCT, fancy upsampling and colour tables, accepted only if pixel-exact on all 1,132 files (the existing oracle); screenshots through an encoder crate.** About −13k lines and about 270 unsafe fns. Effort **M–L**, risk medium: corrupt-input behaviour changes, and the encoder decision needs the caller's sign-off.
6. **Direct DrawState API (D1), replacing gl.rs's GL state machine.** About −2k more lines on top of #1, no raw client-array pointers, and one place for fixed-function state. Verified by draw-stream equality with today's path, so PSNR stays exactly 51.437. Effort **L**, risk low for pixels and medium for test migration (GL-log tests → draw-stream tests via a test-only GL translator).
7. **Globals → a `Renderer` struct with owned World/images/shaders (hunk off the renderer).** Effort **L**, risk medium: compare_state and the layout tests must move to the behavioural level first.
8. **Pointer graph → arenas + typed ids, surfaces → enum, loaders on slices.** This is where most remaining unsafe goes (to about 10%). Effort **XL**, risk medium to high (largest diff; relies on the draw-stream differential tests from #6).

Two small items worth doing on the way: check in q3vk's SPIR-V, or build it without `glslc` (S; cross-platform). Decide separately whether to implement the hardware-gamma/overbright semantics as a swap-time LUT, since today the port never renders overbright (tr_image.rs:2173 with sdl_glimp.rs:389).

On the open question (native .so modules versus a Rust interface): the renderer is unaffected either way. The QVM-ABI structs (refEntity_t, refdef_t, polyVert_t, glconfig_t, fontInfo_t) stay `repr(C)` because the QVM path needs them. `refexport_t`/`refimport_t` are engine-internal (statically linked) and can become a Rust trait regardless of how game modules are loaded.
