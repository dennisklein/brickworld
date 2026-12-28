// The plastic of studs and tubes.

in vec3 v_position;
in vec3 v_normal;
flat in vec4 v_color;
layout(location = 0) out vec4 o_color;

#ifdef GLASS
uniform float u_preview;
#endif

void main() {
    vec3 view = normalize(-v_position);
    vec3 normal = normalize(v_normal);
    // A round edge that is smaller than a pixel would flicker in the sun.
    float pixel = length(v_position) * u_forward.w;
    float gloss = 1.0 - 0.95 * smoothstep(0.35, 1.3, pixel);
    Plastic p = Plastic(v_color.rgb, normal, gloss, sun_shadow(v_position, normal));
    float fade = edge_fade(v_position);
#ifdef GLASS
    o_color = glass(p, view, u_preview > 0.0 ? u_preview : v_color.a, 0.0) * (1.0 - fade);
#else
    o_color = vec4(mix(plastic(p, view), sky_color(-view), fade), 1.0);
#endif
}
