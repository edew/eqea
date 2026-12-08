#version 450
// OpenGL 1.x fixed-function fragment stage: two texture units with
// GL_MODULATE / GL_REPLACE / GL_DECAL / GL_ADD, then the alpha test.

layout(set = 0, binding = 0) uniform sampler2D tex0;
layout(set = 1, binding = 0) uniform sampler2D tex1;

layout(push_constant) uniform Push {
	mat4 mvp;
	vec4 clipPlane;
	uint flags;
	uint alphaFunc;
	float alphaRef;
	uint pad;
} pc;

// flags: per unit, 4 bits at 0 (unit 0) and 4 (unit 1):
//   bit 0 enabled, bits 1-2 env mode, bit 3 texture has no alpha
// bits 9-12: GL_CLAMP on unit 0 s, t, unit 1 s, t. GL 1.x clamps the
// coordinate to 0..1 and then filters with the border; the sampler is
// CLAMP_TO_BORDER, and the level of detail comes from the unclamped
// coordinate as it does in GL.
const uint FLAG_CLAMP = 1u << 9;
const uint ENV_MODULATE = 0u;
const uint ENV_REPLACE = 1u;
const uint ENV_DECAL = 2u;
const uint ENV_ADD = 3u;

// alpha functions, as GL_NEVER..GL_ALWAYS minus 0x200; 8 = no alpha test
const uint AF_NEVER = 0u;
const uint AF_LESS = 1u;
const uint AF_EQUAL = 2u;
const uint AF_LEQUAL = 3u;
const uint AF_GREATER = 4u;
const uint AF_NOTEQUAL = 5u;
const uint AF_GEQUAL = 6u;
const uint AF_ALWAYS = 7u;

layout(location = 0) in vec4 vColor;
layout(location = 1) in vec2 vTc0;
layout(location = 2) in vec2 vTc1;

layout(location = 0) out vec4 outColor;

vec4 texEnv(uint unit, vec4 t, vec4 c) {
	uint mode = (unit >> 1) & 3u;
	bool noAlpha = (unit & 8u) != 0u;
	if (mode == ENV_MODULATE) {
		return t * c;
	} else if (mode == ENV_REPLACE) {
		return noAlpha ? vec4(t.rgb, c.a) : t;
	} else if (mode == ENV_DECAL) {
		return vec4(mix(c.rgb, t.rgb, t.a), c.a);
	}
	return vec4(min(c.rgb + t.rgb, vec3(1.0)), c.a * t.a);
}

vec4 sampleUnit(sampler2D t, vec2 tc, uint clampBits, vec2 dx, vec2 dy) {
	if (clampBits == 0u) {
		return texture(t, tc);
	}
	if ((clampBits & 1u) != 0u) {
		tc.x = clamp(tc.x, 0.0, 1.0);
	}
	if ((clampBits & 2u) != 0u) {
		tc.y = clamp(tc.y, 0.0, 1.0);
	}
	return textureGrad(t, tc, dx, dy);
}

void main() {
	vec4 c = vColor;
	uint u0 = pc.flags & 15u;
	uint u1 = (pc.flags >> 4) & 15u;
	uint clampBits = (pc.flags / FLAG_CLAMP) & 15u;
	// derivatives in uniform control flow, for the clamped units
	vec2 d0x = dFdx(vTc0), d0y = dFdy(vTc0);
	vec2 d1x = dFdx(vTc1), d1y = dFdy(vTc1);
	if ((u0 & 1u) != 0u) {
		c = texEnv(u0, sampleUnit(tex0, vTc0, clampBits & 3u, d0x, d0y), c);
	}
	if ((u1 & 1u) != 0u) {
		c = texEnv(u1, sampleUnit(tex1, vTc1, clampBits >> 2, d1x, d1y), c);
	}
	float a = c.a;
	float r = pc.alphaRef;
	bool pass = true;
	switch (pc.alphaFunc) {
	case AF_NEVER: pass = false; break;
	case AF_LESS: pass = a < r; break;
	case AF_EQUAL: pass = a == r; break;
	case AF_LEQUAL: pass = a <= r; break;
	case AF_GREATER: pass = a > r; break;
	case AF_NOTEQUAL: pass = a != r; break;
	case AF_GEQUAL: pass = a >= r; break;
	default: break;
	}
	if (!pass) {
		discard;
	}
	outColor = c;
}
