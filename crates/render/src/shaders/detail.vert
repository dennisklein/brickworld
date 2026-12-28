// Studs and tubes of terrain. One draw call draws those of one chunk.

layout(location = 0) in vec3 a_position;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec3 i_position;
layout(location = 3) in uint i_color;

uniform vec3 u_offset;
// The way from the base into the block: down for a stud, up for a tube.
uniform float u_inside;

#ifdef DEPTH
uniform mat4 u_light;
#else
out vec3 v_position;
out vec3 v_normal;
flat out vec4 v_color;
#endif

void main() {
    vec3 base = i_position + u_offset;
#ifdef DEPTH
    gl_Position = u_light * vec4(base + a_position, 1.0);
#else
    // VIS-07: a stud becomes flat before its shape goes away, so nothing jumps.
    float height = 1.0 - smoothstep(u_ranges.z, u_ranges.w, length(base));
    vec3 position = base + a_position * vec3(1.0, max(height, 0.01), 1.0);
    v_position = position;
    v_normal = normalize(mix(vec3(0.0, sign(a_normal.y + 0.5), 0.0), a_normal, max(height, 0.05)));
    v_color = u_palette[i_color];
    v_color.rgb *= block_shade(i_position + vec3(0.0, u_inside, 0.0));
    gl_Position = u_view_projection * vec4(position, 1.0);
#endif
}
