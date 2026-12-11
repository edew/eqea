// OpenGL 1.x fixed-function pipeline as the Quake III renderer uses it: no
// lighting, no texgen, no texture matrices; one user clip plane; two
// texture units with GL_MODULATE / GL_REPLACE / GL_DECAL / GL_ADD, then the
// alpha test.

struct Push {
	mvp: mat4x4<f32>,	// projection * modelview
	clip_plane: vec4<f32>,	// GL_CLIP_PLANE0 in object space
	flags: u32,
	alpha_func: u32,
	alpha_ref: f32,
	pad: u32,
}

@group(0) @binding(0) var tex0: texture_2d<f32>;
@group(0) @binding(1) var samp0: sampler;
@group(1) @binding(0) var tex1: texture_2d<f32>;
@group(1) @binding(1) var samp1: sampler;
@group(2) @binding(0) var<uniform> pc: Push;

// flags: per unit, 4 bits at 0 (unit 0) and 4 (unit 1):
//   bit 0 enabled, bits 1-2 env mode, bit 3 texture has no alpha
// bit 8: the clip plane is on
// bits 9-12: GL_CLAMP on unit 0 s, t, unit 1 s, t. GL 1.x clamps the
// coordinate to 0..1 and then filters with the border; the sampler is
// clamp-to-border, and the level of detail comes from the unclamped
// coordinate as it does in GL.
const FLAG_CLIP: u32 = 256u;
const FLAG_CLAMP: u32 = 512u;
const ENV_MODULATE: u32 = 0u;
const ENV_REPLACE: u32 = 1u;
const ENV_DECAL: u32 = 2u;

struct VOut {
	@builtin(position) pos: vec4<f32>,
	@location(0) color: vec4<f32>,
	@location(1) tc0: vec2<f32>,
	@location(2) tc1: vec2<f32>,
	// the clip plane's distance: GL clips where it is negative, which the
	// fragment stage does per pixel (WGSL has no clip distances)
	@location(3) clip: f32,
}

@vertex
fn vs_main(
	@location(0) in_pos: vec3<f32>,
	@location(1) in_color: vec4<f32>,
	@location(2) in_tc0: vec2<f32>,
	@location(3) in_tc1: vec2<f32>,
) -> VOut {
	var o: VOut;
	let p = vec4<f32>(in_pos, 1.0);
	var q = pc.mvp * p;
	// GL's depth is -1..1, WebGPU's 0..1: map z to 0..w, which clips the
	// same
	q.z = 0.5 * (q.z + q.w);
	o.pos = q;
	o.color = in_color;
	o.tc0 = in_tc0;
	o.tc1 = in_tc1;
	o.clip = select(1.0, dot(pc.clip_plane, p), (pc.flags & FLAG_CLIP) != 0u);
	return o;
}

fn tex_env(unit: u32, t_in: vec4<f32>, c: vec4<f32>) -> vec4<f32> {
	let mode = (unit >> 1u) & 3u;
	let no_alpha = (unit & 8u) != 0u;
	// a texture with no alpha samples as opaque
	var t = t_in;
	if (no_alpha) {
		t.a = 1.0;
	}
	if (mode == ENV_MODULATE) {
		return t * c;
	} else if (mode == ENV_REPLACE) {
		return select(t, vec4<f32>(t.rgb, c.a), no_alpha);
	} else if (mode == ENV_DECAL) {
		return vec4<f32>(mix(c.rgb, t.rgb, t.a), c.a);
	}
	return vec4<f32>(min(c.rgb + t.rgb, vec3<f32>(1.0)), c.a * t.a);
}

@fragment
fn fs_main(in: VOut) -> @location(0) vec4<f32> {
	var c = in.color;
	let u0 = pc.flags & 15u;
	let u1 = (pc.flags >> 4u) & 15u;
	let clamp_bits = (pc.flags / FLAG_CLAMP) & 15u;
	// derivatives in uniform control flow, for the clamped units
	let d0x = dpdx(in.tc0);
	let d0y = dpdy(in.tc0);
	let d1x = dpdx(in.tc1);
	let d1y = dpdy(in.tc1);
	if ((u0 & 1u) != 0u) {
		var tc = in.tc0;
		var t: vec4<f32>;
		if ((clamp_bits & 3u) == 0u) {
			t = textureSample(tex0, samp0, tc);
		} else {
			if ((clamp_bits & 1u) != 0u) {
				tc.x = clamp(tc.x, 0.0, 1.0);
			}
			if ((clamp_bits & 2u) != 0u) {
				tc.y = clamp(tc.y, 0.0, 1.0);
			}
			t = textureSampleGrad(tex0, samp0, tc, d0x, d0y);
		}
		c = tex_env(u0, t, c);
	}
	if ((u1 & 1u) != 0u) {
		var tc = in.tc1;
		var t: vec4<f32>;
		if (((clamp_bits >> 2u) & 3u) == 0u) {
			t = textureSample(tex1, samp1, tc);
		} else {
			if (((clamp_bits >> 2u) & 1u) != 0u) {
				tc.x = clamp(tc.x, 0.0, 1.0);
			}
			if (((clamp_bits >> 2u) & 2u) != 0u) {
				tc.y = clamp(tc.y, 0.0, 1.0);
			}
			t = textureSampleGrad(tex1, samp1, tc, d1x, d1y);
		}
		c = tex_env(u1, t, c);
	}
	// alpha functions, as GL_NEVER..GL_ALWAYS minus 0x200; 8 = no alpha test
	let a = c.a;
	let r = pc.alpha_ref;
	var keep = true;
	switch (pc.alpha_func) {
		case 0u: { keep = false; }
		case 1u: { keep = a < r; }
		case 2u: { keep = a == r; }
		case 3u: { keep = a <= r; }
		case 4u: { keep = a > r; }
		case 5u: { keep = a != r; }
		case 6u: { keep = a >= r; }
		default: {}
	}
	if (!keep || in.clip < 0.0) {
		discard;
	}
	return c;
}
