// A brick of the pack. One draw call draws all visible bricks with the same shape.

layout(location = 0) in vec3 a_position;
layout(location = 1) in vec3 a_normal;
// COL-07: opacity 0 is the body color of the brick, 1 is this fixed color.
layout(location = 2) in vec4 a_tint;
layout(location = 3) in vec3 i_position;
layout(location = 4) in vec4 i_turn;
layout(location = 5) in uint i_color;

// 0: the full shape. 1: only the body. 2: only parts with a fixed color.
uniform int u_part;

#ifdef DEPTH
uniform mat4 u_light;
#else
out vec3 v_position;
out vec3 v_local;
out vec3 v_local_normal;
flat out vec4 v_turn;
out vec4 v_color;
#endif

vec3 turned(vec4 q, vec3 v) {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

void main() {
    bool is_fixed = a_tint.a > 0.5;
    if ((u_part == 1 && is_fixed) || (u_part == 2 && !is_fixed)) {
        // A triangle without a size, outside the image.
        gl_Position = vec4(0.0, 0.0, 2.0, 1.0);
        return;
    }
    vec4 turn = normalize(i_turn);
    vec3 position = i_position + turned(turn, a_position);
#ifdef DEPTH
    gl_Position = u_light * vec4(position, 1.0);
#else
    vec4 body = u_palette[i_color];
    v_color = is_fixed ? vec4(pow(a_tint.rgb, vec3(2.2)), 1.0) : body;
    v_position = position;
    v_local = a_position;
    v_local_normal = a_normal;
    v_turn = turn;
    gl_Position = u_view_projection * vec4(position, 1.0);
#endif
}
