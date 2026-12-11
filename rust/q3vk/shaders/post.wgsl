// The passes that are not the fixed-function draw: glClear inside the
// scissor, and the frame's way to the window.

struct Clear {
	color: vec4<f32>,
	depth: f32,
}

@group(2) @binding(0) var<uniform> clear: Clear;

// one triangle that covers the whole target
fn corner(i: u32) -> vec2<f32> {
	let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
	return p * 2.0 - 1.0;
}

@vertex
fn clear_vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
	return vec4<f32>(corner(i), clear.depth, 1.0);
}

@fragment
fn clear_fs() -> @location(0) vec4<f32> {
	return clear.color;
}

// The gamma pass: each channel of the frame through its 256-entry ramp, as
// a display's hardware gamma ramp (GLimp_SetGamma) maps the frame when it
// is shown. Exact: a UNORM8 texel times 255, rounded, is the byte, and the
// ramp's byte over 255 is stored back as that byte. Without a ramp, or in a
// window of another size than the frame, it is the copy of the frame.
struct Show {
	frame_size: vec2<f32>,
	target_size: vec2<f32>,
	ramp: u32,
}

@group(0) @binding(0) var frame_tex: texture_2d<f32>;
@group(0) @binding(1) var ramp_tex: texture_2d<f32>;
@group(0) @binding(2) var frame_samp: sampler;
@group(0) @binding(3) var<uniform> show: Show;

@vertex
fn show_vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
	return vec4<f32>(corner(i), 0.0, 1.0);
}

@fragment
fn show_fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
	var c: vec4<f32>;
	if (all(show.frame_size == show.target_size)) {
		c = textureLoad(frame_tex, vec2<i32>(p.xy), 0);
	} else {
		c = textureSampleLevel(frame_tex, frame_samp, p.xy / show.target_size, 0.0);
	}
	if (show.ramp != 0u) {
		let i = vec3<i32>(round(c.rgb * 255.0));
		c = vec4<f32>(
			textureLoad(ramp_tex, vec2<i32>(i.r, 0), 0).r,
			textureLoad(ramp_tex, vec2<i32>(i.g, 0), 0).g,
			textureLoad(ramp_tex, vec2<i32>(i.b, 0), 0).b,
			c.a);
	}
	return c;
}
