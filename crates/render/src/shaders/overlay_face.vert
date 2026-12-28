layout(location = 0) in vec3 a_position;
layout(location = 1) in vec4 a_color;
uniform vec3 u_offset;
flat out vec4 v_color;
void main() {
    v_color = vec4(pow(a_color.rgb, vec3(2.2)) * a_color.a, a_color.a);
    gl_Position = u_view_projection * vec4(a_position + u_offset, 1.0);
}
