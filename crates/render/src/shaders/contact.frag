// VIS-03: contact shading. It reads the depth of the image and finds how much of the
// space around each point is full. Glass is not in this image yet, so it gets none.

in vec2 v_uv;
layout(location = 0) out vec4 o_color;
uniform highp sampler2D u_depth;
// The clip planes.
uniform vec2 u_planes;

// The size of the space that a point sees, in LDU.
const float RADIUS = 15.0;
const int SAMPLES = 10;

float distance_at(ivec2 at) {
    ivec2 last = textureSize(u_depth, 0) - 1;
    float d = texelFetch(u_depth, clamp(at, ivec2(0), last), 0).r * 2.0 - 1.0;
    return 2.0 * u_planes.x * u_planes.y / (u_planes.y + u_planes.x - d * (u_planes.y - u_planes.x));
}

vec3 point_at(ivec2 at, vec2 size) {
    vec2 ndc = (vec2(at) + 0.5) / size * 2.0 - 1.0;
    vec3 ray = u_forward.xyz + u_right.xyz * ndc.x + u_up.xyz * ndc.y;
    return ray * distance_at(at);
}

void main() {
    vec2 size = vec2(textureSize(u_depth, 0));
    ivec2 here = ivec2(v_uv * size);
    float z = distance_at(here);
    vec3 p = point_at(here, size);
    // The radius on the screen. The shading goes away when it is only some pixels.
    float radius = RADIUS / (z * u_forward.w) * size.y / u_options.w;
    float strength = smoothstep(2.0, 7.0, radius) * (1.0 - edge_fade(p));
    // The green and blue values keep the distance for the blur filter.
    float coded = clamp(z / u_planes.y, 0.0, 1.0) * 255.0;
    vec2 kept = vec2(floor(coded) / 255.0, fract(coded));
    if (strength <= 0.0) {
        o_color = vec4(1.0, kept, 1.0);
        return;
    }
    // The normal from the nearer of the two neighbors on each axis, so it is also
    // correct at the edge of a shape.
    vec3 l = p - point_at(here - ivec2(1, 0), size), r = point_at(here + ivec2(1, 0), size) - p;
    vec3 d = p - point_at(here - ivec2(0, 1), size), u = point_at(here + ivec2(0, 1), size) - p;
    vec3 dx = dot(l, l) < dot(r, r) ? l : r;
    vec3 dy = dot(d, d) < dot(u, u) ? d : u;
    vec3 normal = normalize(cross(dx, dy));

    vec2 pixel = gl_FragCoord.xy;
    float noise = fract(52.9829189 * fract(dot(pixel, vec2(0.06711056, 0.00583715))));
    radius = min(radius, size.y * 0.2);
    float sum = 0.0;
    for (int i = 0; i < SAMPLES; i++) {
        float part = (float(i) + 0.5) / float(SAMPLES);
        float angle = (float(i) * 0.6180340 * 6.2831853 * 1.0) + noise * 6.2831853;
        vec2 offset = vec2(cos(angle), sin(angle)) * max(part * radius, 1.5);
        vec3 v = point_at(here + ivec2(round(offset)), size) - p;
        float vv = dot(v, v), vn = dot(v, normal) - 0.12 - z * 0.0004;
        float f = max(1.0 - vv / (RADIUS * RADIUS), 0.0);
        sum += f * f * max(vn / (sqrt(vv) + 0.4), 0.0);
    }
    float open = max(1.0 - sum * 3.8 / float(SAMPLES), 0.0);
    o_color = vec4(mix(1.0, open, strength), kept, 1.0);
}
