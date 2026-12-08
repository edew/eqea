#version 450
// OpenGL 1.x fixed-function vertex stage as the Quake III renderer uses it:
// no lighting, no texgen, no texture matrices; one user clip plane.

layout(push_constant) uniform Push {
	mat4 mvp;		// projection * modelview
	vec4 clipPlane;		// GL_CLIP_PLANE0 in object space
	uint flags;
	uint alphaFunc;
	float alphaRef;
	uint pad;
} pc;

const uint FLAG_CLIP = 1u << 8;
const uint FLAG_ZHALF = 1u << 13;	// no depth clip control: map z to 0..w

layout(location = 0) in vec3 inPos;
layout(location = 1) in vec4 inColor;
layout(location = 2) in vec2 inTc0;
layout(location = 3) in vec2 inTc1;

layout(location = 0) out vec4 vColor;
layout(location = 1) out vec2 vTc0;
layout(location = 2) out vec2 vTc1;

out gl_PerVertex {
	vec4 gl_Position;
	float gl_ClipDistance[1];
};

void main() {
	vec4 p = vec4(inPos, 1.0);
	gl_Position = pc.mvp * p;
	if ((pc.flags & FLAG_ZHALF) != 0u) {
		gl_Position.z = 0.5 * (gl_Position.z + gl_Position.w);
	}
	gl_ClipDistance[0] = (pc.flags & FLAG_CLIP) != 0u ? dot(pc.clipPlane, p) : 1.0;
	vColor = inColor;
	vTc0 = inTc0;
	vTc1 = inTc1;
}
