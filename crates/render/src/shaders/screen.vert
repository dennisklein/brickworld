// One triangle that covers the image.
out vec2 v_uv;
void main() {
    vec2 at = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
    v_uv = at * 0.5 + 0.5;
    gl_Position = vec4(at, 1.0, 1.0);
}
