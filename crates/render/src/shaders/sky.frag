// VIS-05: a blue gradient with a sun, or a black sky with stars and a distant sun.

in vec2 v_uv;
layout(location = 0) out vec4 o_color;

vec3 random3(vec3 p) {
    uvec3 c = uvec3(ivec3(p)) * uvec3(1597334673u, 3812015801u, 2798796415u);
    uint h = c.x ^ c.y ^ c.z;
    uvec3 k = h * uvec3(1597334673u, 3812015801u, 2798796415u);
    k ^= k >> 16;
    return vec3(k & 0xffffu) / 65535.0;
}

// One layer of stars. Each cell of a grid around the camera can have one.
vec3 stars(vec3 direction, float grid, float amount, float strength) {
    vec3 p = direction * grid;
    vec3 cell = floor(p);
    vec3 r = random3(cell + 200.0);
    if (r.x > amount) return vec3(0.0);
    vec3 star = normalize(cell + 0.25 + 0.5 * random3(cell + 700.0));
    // A star is as large as a pixel, so it does not flicker when the camera turns.
    float size = max(u_forward.w * 0.7, 0.0007);
    float d = length(direction - star) / size;
    float light = exp(-d * d) * strength * (0.15 + 1.6 * r.y * r.y * r.y);
    return light * mix(vec3(1.0, 0.82, 0.66), vec3(0.72, 0.84, 1.0), r.z);
}

void main() {
    vec2 at = v_uv * 2.0 - 1.0;
    vec3 direction = normalize(u_forward.xyz + u_right.xyz * at.x + u_up.xyz * at.y);
    vec3 color = sky_color(direction);
    if (u_zenith.w > 0.0) {
        vec3 light = stars(direction, 24.0, 0.05, 2.2) + stars(direction, 60.0, 0.05, 0.9)
            + stars(direction, 110.0, 0.07, 0.35);
        // The world fades into the sky at the horizon, so there are no stars near it.
        color += light * u_zenith.w * smoothstep(-0.02, 0.12, direction.y + u_zenith.w - 1.0);
    }
    // The sun disc. The angle between two near directions is the length between them.
    float d = length(direction - u_to_sun.xyz);
    float size = u_zenith.w > 0.0 ? 0.013 : 0.030;
    float disc = 1.0 - smoothstep(size, size + 0.003, d);
    color += u_horizon.w * disc * mix(vec3(1.0), vec3(1.0, 0.93, 0.78), 0.8);
    o_color = vec4(color, 1.0);
}
