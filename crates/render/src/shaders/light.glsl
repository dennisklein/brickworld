// Sky, shadows and plastic. Positions are relative to the camera.

uniform highp sampler2DArrayShadow u_shadow_map;

// The sky without stars and sun disc. VIS-05.
vec3 sky_color(vec3 direction) {
    float up = clamp(direction.y, 0.0, 1.0);
    vec3 color = mix(u_horizon.rgb, u_zenith.rgb, 1.0 - pow(1.0 - up, 3.2));
    color = mix(color, u_below.rgb, smoothstep(0.0, -0.25, direction.y));
    float near_sun = max(dot(direction, u_to_sun.xyz), 0.0);
    color += u_sun.rgb * u_below.w * (0.10 * pow(near_sun, 24.0) + 0.35 * pow(near_sun, 400.0));
    return color;
}

// What a surface reflects: the sky above, and the ground below.
vec3 reflected_color(vec3 direction) {
    vec3 ground = (u_ambient_down.rgb + u_sun.rgb * 0.15) * 0.45;
    vec3 sky = mix(u_horizon.rgb, u_zenith.rgb, smoothstep(0.0, 0.9, direction.y));
    return mix(ground, sky, smoothstep(-0.12, 0.16, direction.y));
}

float shadow_read(vec2 base, vec2 offset, float map, float depth) {
    return texture(u_shadow_map, vec4(base + offset / u_shadow_texel.w, map, depth));
}

// A soft filter of 5 x 5 pixels with 9 reads. The graphics card mixes 4 pixels in each
// read, so the position of a read inside its pixels gives the weight.
float shadow_tap(int map, vec3 at) {
    vec2 pixel = at.xy * u_shadow_texel.w;
    vec2 base = floor(pixel + 0.5);
    vec2 s = pixel + 0.5 - base;
    base = (base - 0.5) / u_shadow_texel.w;
    vec2 w0 = 4.0 - 3.0 * s, w2 = 1.0 + 3.0 * s;
    vec2 o0 = (3.0 - 2.0 * s) / w0 - 2.0, o1 = (3.0 + s) / 7.0, o2 = s / w2 + 2.0;
    vec3 wx = vec3(w0.x, 7.0, w2.x), wy = vec3(w0.y, 7.0, w2.y);
    vec3 ox = vec3(o0.x, o1.x, o2.x), oy = vec3(o0.y, o1.y, o2.y);
    float sum = 0.0;
    for (int y = 0; y < 3; y++) {
        for (int x = 0; x < 3; x++) {
            sum += wx[x] * wy[y] * shadow_read(base, vec2(ox[x], oy[y]), float(map), at.z);
        }
    }
    return sum / 144.0;
}

// VIS-02: 1 in the sun and 0 in the shadow.
float sun_shadow(vec3 position, vec3 normal) {
    float slope = 1.0 - clamp(dot(normal, u_to_sun.xyz), 0.0, 1.0);
    float before = 1.0, rest = 1.0;
    float result = 0.0;
    for (int map = 0; map < 3; map++) {
        float texel = u_shadow_texel[map];
        vec3 moved = position + normal * texel * (0.6 + 1.6 * slope) + u_to_sun.xyz * texel * 0.6;
        vec3 at = (u_shadow_matrix[map] * vec4(moved, 1.0)).xyz;
        vec2 border = abs(at.xy - 0.5) * 2.0;
        float inside = 1.0 - smoothstep(0.86, 0.98, max(border.x, border.y));
        if (inside > 0.0) {
            result += rest * inside * shadow_tap(map, at);
            rest *= 1.0 - inside;
            if (rest <= 0.001) break;
        }
    }
    return result + rest;
}

// A highlight (GGX) of a surface with this roughness.
float highlight(vec3 normal, vec3 view, float roughness) {
    vec3 middle = normalize(u_to_sun.xyz + view);
    float a = roughness * roughness;
    float a2 = a * a;
    float nh = max(dot(normal, middle), 0.0);
    float d = nh * nh * (a2 - 1.0) + 1.0;
    float lh = max(dot(u_to_sun.xyz, middle), 0.05);
    // The usual approximation of the visibility term.
    return a2 / (4.0 * d * d * max(lh * lh, 0.1) * (roughness * 4.0 + 2.0));
}

struct Plastic {
    vec3 color;
    vec3 normal;
    // 1 for a clean glossy surface. Less for a surface with many small details.
    float gloss;
    // 1 in the sun.
    float light;
};

// VIS-01: strong color, a soft highlight, a sharp clear-coat shine and a little sky.
vec3 shine_of(Plastic p, vec3 view) {
    float sun = max(dot(p.normal, u_to_sun.xyz), 0.0) * p.light;
    float soft = highlight(p.normal, view, 0.42) * 0.20;
    float sharp = min(highlight(p.normal, view, 0.17) * 0.5, 7.0) * p.gloss;
    float facing = clamp(dot(p.normal, view), 0.0, 1.0);
    float edge = 0.052 + 0.40 * pow(1.0 - facing, 5.0);
    vec3 mirror = reflected_color(reflect(-view, p.normal));
    return u_sun.rgb * sun * (soft + sharp) + mirror * edge * p.gloss * (0.55 + 0.45 * p.light);
}

vec3 plastic(Plastic p, vec3 view) {
    float sun = max(dot(p.normal, u_to_sun.xyz), 0.0) * p.light;
    vec3 around = mix(u_ambient_down.rgb, u_ambient_up.rgb, p.normal.y * 0.5 + 0.5);
    // Two sides of a brick in the shadow are not equal, so its shape stays clear.
    around *= 1.0 + 0.10 * p.normal.x - 0.06 * p.normal.z;
    return p.color * (u_sun.rgb * sun + around) + shine_of(p, view);
}

// VIS-04: a glass body with a shine and brighter rims. The result has its opacity
// already in the color.
vec4 glass(Plastic p, vec3 view, float opacity, float rim) {
    float sun = abs(dot(p.normal, u_to_sun.xyz)) * 0.6 + 0.4;
    vec3 around = mix(u_ambient_down.rgb, u_ambient_up.rgb, p.normal.y * 0.5 + 0.5);
    vec3 body = p.color * (u_sun.rgb * sun * mix(0.35, 1.0, p.light) + around);
    float facing = clamp(dot(p.normal, view), 0.0, 1.0);
    rim = max(rim, pow(1.0 - facing, 3.0));
    float cover = clamp(opacity * (0.70 + 0.75 * rim), 0.0, 0.95);
    vec3 light = body * cover * (1.0 + 1.1 * rim) + shine_of(p, view) * 1.6;
    return vec4(light, cover);
}

// G-16: 0 near the camera and 1 at the edge of the world.
float edge_fade(vec3 position) {
    return smoothstep(u_ranges.x, u_ranges.y, length(position.xz));
}
