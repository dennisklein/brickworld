// The last step: glow, brightness and sRGB. VIS-06: highlights are bright, and the
// strong colors of the plastic stay as they are.
in vec2 v_uv;
layout(location = 0) out vec4 o_color;
uniform sampler2D u_image;
uniform sampler2D u_glow;
uniform float u_glow_strength;

const float START = 0.80;

vec3 compressed(vec3 color) {
    float top = max(color.r, max(color.g, color.b));
    if (top <= START) return color;
    float room = 1.0 - START;
    float value = 1.0 - room * room / (top + room - START);
    color *= value / top;
    // A very bright highlight becomes white.
    return mix(color, vec3(value), 1.0 - 1.0 / (0.12 * (top - value) + 1.0));
}

void main() {
    vec3 color = texture(u_image, v_uv).rgb;
    color += texture(u_glow, v_uv).rgb * u_glow_strength;
    color = compressed(color);
    vec3 srgb = mix(color * 12.92, 1.055 * pow(max(color, 0.0), vec3(1.0 / 2.4)) - 0.055,
        step(0.0031308, color));
    // A little noise, so the sky has no visible steps.
    float noise = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
    o_color = vec4(srgb + (noise - 0.5) / 255.0, 1.0);
}
