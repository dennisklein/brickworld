// A line with a width in pixels. WebGL has only thin lines.
layout(location = 0) in vec3 i_from;
layout(location = 1) in vec3 i_to;
layout(location = 2) in vec4 i_color;
uniform vec3 u_offset;
uniform float u_width;
flat out vec4 v_color;

const float NEAR = 4.0;

void main() {
    vec4 a = u_view_projection * vec4(i_from + u_offset, 1.0);
    vec4 b = u_view_projection * vec4(i_to + u_offset, 1.0);
    // A point behind the camera has no position on the screen: cut the line there.
    if (a.w < NEAR && b.w < NEAR) {
        gl_Position = vec4(0.0, 0.0, 2.0, 1.0);
        return;
    }
    if (a.w < NEAR) a = mix(a, b, (NEAR - a.w) / (b.w - a.w));
    if (b.w < NEAR) b = mix(b, a, (NEAR - b.w) / (a.w - b.w));
    vec2 size = u_options.zw;
    vec2 along = (b.xy / b.w - a.xy / a.w) * size;
    along = length(along) > 0.001 ? normalize(along) : vec2(1.0, 0.0);
    vec2 across = vec2(-along.y, along.x);
    bool end = gl_VertexID >= 2;
    vec4 p = end ? b : a;
    float side = (gl_VertexID & 1) == 0 ? -1.0 : 1.0;
    p.xy += (across * side + along * (end ? 1.0 : -1.0)) * u_width / size * p.w;
    // In front of the faces that the line lies on.
    p.z -= 0.0004 * p.w;
    v_color = vec4(pow(i_color.rgb, vec3(2.2)) * i_color.a, i_color.a);
    gl_Position = p;
}
