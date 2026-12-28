// A light stud grid, and an arrow that shows the front of the object.
in vec3 v_position;
in vec2 v_floor;
layout(location = 0) out vec4 o_color;

// xy: the middle of the grid. z: half of its size. w: not used.
uniform vec4 u_area;
// xy: the start of the arrow. zw: the direction of the nose.
uniform vec4 u_arrow;

// The part of a pixel that lines with this distance cover.
float grid_line(vec2 at, float step_size, float width) {
    vec2 size = max(fwidth(at), vec2(0.0001));
    vec2 d = abs(mod(at + step_size * 0.5, step_size) - step_size * 0.5);
    vec2 cover = clamp((width * 0.5 - d) / size + 0.5, 0.0, 1.0);
    cover *= 1.0 - smoothstep(step_size * 0.15, step_size * 0.5, size);
    return max(cover.x, cover.y);
}

float triangle(vec2 p, float length_, float half_width) {
    // The tip is at the origin and the base is at -length_.
    float inside = half_width * (-p.y / length_) - abs(p.x);
    return min(inside * length_ / length(vec2(length_, half_width)), p.y + length_);
}

void main() {
    float away = length(v_floor - u_area.xy) / u_area.z;
    float edge = 1.0 - smoothstep(0.35, 1.0, away);
    float shadow = sun_shadow(v_position, vec3(0.0, 1.0, 0.0));
    float light = mix(0.35, 1.0, shadow);
    vec3 grid = vec3(0.030, 0.048, 0.080) * grid_line(v_floor, 20.0, 0.7)
        + vec3(0.055, 0.085, 0.140) * grid_line(v_floor, 160.0, 1.4);
    vec3 color = grid * light + vec3(0.006, 0.008, 0.013) * light;
    float cover = 0.45 * edge;

    // The arrow: a shaft and a head, in the space of its direction.
    vec2 q = v_floor - u_arrow.xy;
    vec2 p = vec2(dot(q, vec2(-u_arrow.w, u_arrow.z)), dot(q, u_arrow.zw));
    float head = triangle(p - vec2(0.0, 76.0), 36.0, 26.0);
    float shaft = min(9.0 - abs(p.x), min(p.y, 41.0 - p.y));
    float arrow = max(head, shaft);
    float soft = max(fwidth(arrow), 0.0001);
    float on = clamp(arrow / soft + 0.5, 0.0, 1.0);
    vec3 yellow = vec3(0.94, 0.54, 0.02);
    color = mix(color * edge, yellow * light * 0.8, on * 0.9);
    o_color = vec4(color, mix(cover, 0.9, on));
}
