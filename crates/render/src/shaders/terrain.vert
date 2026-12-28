// The blocks of a terrain chunk.

layout(location = 0) in vec3 a_position;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in uint a_color;
layout(location = 3) in uint a_flags;

// The origin of the mesh relative to the camera.
uniform vec3 u_offset;

#ifdef DEPTH
uniform mat4 u_light;
#else
out vec3 v_position;
out vec3 v_local;
flat out vec3 v_normal;
flat out vec4 v_color;
flat out uint v_flags;
#endif

void main() {
    vec3 position = a_position + u_offset;
#ifdef DEPTH
    gl_Position = u_light * vec4(position, 1.0);
#else
    v_position = position;
    v_local = a_position;
    v_normal = a_normal;
    v_color = u_palette[a_color];
    v_flags = a_flags;
    gl_Position = u_view_projection * vec4(position, 1.0);
#endif
}
