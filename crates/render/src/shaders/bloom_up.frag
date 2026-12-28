// Makes the glow image twice as large with a soft filter.
in vec2 v_uv;
layout(location = 0) out vec4 o_color;
uniform sampler2D u_image;
void main() {
    vec2 s = 1.0 / vec2(textureSize(u_image, 0));
    vec3 color = texture(u_image, v_uv).rgb * 4.0;
    for (int i = 0; i < 4; i++) {
        vec2 o = vec2((i & 1) == 0 ? -1.0 : 1.0, i < 2 ? -1.0 : 1.0);
        color += texture(u_image, v_uv + o * s).rgb;
        color += texture(u_image, v_uv + (i < 2 ? vec2(o.x, 0.0) : vec2(0.0, o.x)) * s).rgb * 2.0;
    }
    o_color = vec4(color / 16.0, 1.0);
}
