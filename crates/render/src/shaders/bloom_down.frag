// Makes the image half as large. The first step keeps only bright highlights.
in vec2 v_uv;
layout(location = 0) out vec4 o_color;
uniform sampler2D u_image;
uniform float u_first;

vec3 bright(vec2 at) {
    vec3 color = clamp(texture(u_image, at).rgb, 0.0, 12.0);
    float top = max(color.r, max(color.g, color.b));
    return u_first > 0.5 ? color * smoothstep(1.0, 2.2, top) : color;
}

void main() {
    vec2 s = 1.0 / vec2(textureSize(u_image, 0));
    vec3 color = bright(v_uv) * 0.5;
    color += (bright(v_uv + s) + bright(v_uv - s) + bright(v_uv + vec2(s.x, -s.y))
        + bright(v_uv + vec2(-s.x, s.y))) * 0.125;
    o_color = vec4(color, 1.0);
}
