#version 450
// The gamma pass: each channel of the frame through its 256-entry ramp, as
// a display's hardware gamma ramp (GLimp_SetGamma) maps the frame when it
// is shown. Exact: a UNORM8 texel times 255, rounded, is the byte, and the
// ramp's byte over 255 is stored back as that byte.

layout(set = 0, binding = 0) uniform sampler2D frame;
layout(set = 1, binding = 0) uniform sampler2D ramp;	// 256x1: red, green, blue ramps

layout(location = 0) out vec4 outColor;

void main() {
	vec4 c = texelFetch(frame, ivec2(gl_FragCoord.xy), 0);
	ivec3 i = ivec3(round(c.rgb * 255.0));
	outColor = vec4(texelFetch(ramp, ivec2(i.r, 0), 0).r,
		texelFetch(ramp, ivec2(i.g, 0), 0).g,
		texelFetch(ramp, ivec2(i.b, 0), 0).b,
		c.a);
}
