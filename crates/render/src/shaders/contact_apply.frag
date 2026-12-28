// Multiplies the image by the contact shading. The color of the shade is not gray:
// light that comes from near plastic is warm.
in vec2 v_uv;
layout(location = 0) out vec4 o_color;
uniform sampler2D u_image;
void main() {
    float open = texture(u_image, v_uv).r;
    float dark = (1.0 - open) * 0.95;
    o_color = vec4(1.0 - dark * vec3(0.94, 0.98, 1.0), 1.0);
}
