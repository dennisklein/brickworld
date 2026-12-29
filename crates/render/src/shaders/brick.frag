// The plastic of a brick, with a small round edge that the model does not have.

in vec3 v_position;
in vec3 v_local;
in vec3 v_local_normal;
flat in vec4 v_turn;
in vec4 v_color;
layout(location = 0) out vec4 o_color;

// The box around the body, without studs, and the highest point of the studs.
uniform vec3 u_body_min;
uniform vec3 u_body_max;
uniform float u_stud_top;

#ifdef GHOST
// The color of the state and its opacity (PRT-02).
uniform vec4 u_ghost;
#endif

// The width of the round edge in LDU. On glass it is also the bright rim (VIS-04).
#ifdef GLASS
const float EDGE = 1.5;
#else
const float EDGE = 0.9;
#endif

vec3 turned(vec4 q, vec3 v) {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

void main() {
    vec3 view = normalize(-v_position);
    vec3 normal = normalize(v_local_normal);
    float pixel = length(v_position) * u_forward.w;
    // The edge goes away when it is smaller than a pixel.
    float visible = 1.0 - smoothstep(0.5, 1.6, pixel);
    float line = 0.0, round_edge = 0.0;
    if (visible > 0.0) {
        vec3 low = v_local - u_body_min, high = u_body_max - v_local;
        vec3 near = min(low, high);
        vec3 side = sign(low - high);
        // Only for the sides that this face does not look at, and not for studs.
        vec3 on = step(abs(normal), vec3(0.6)) * step(vec3(-0.02), near.xxx)
            * step(vec3(-0.02), near.yyy) * step(vec3(-0.02), near.zzz);
        vec3 bend = (1.0 - smoothstep(0.0, EDGE, near)) * on;
        // The top edge of a stud.
        bend.y = max(bend.y, (1.0 - smoothstep(0.0, EDGE * 0.8, u_stud_top - v_local.y))
            * step(abs(normal.y), 0.6) * step(0.02, -high.y));
        side.y = high.y < 0.0 ? 1.0 : side.y;
        round_edge = max(bend.x, max(bend.y, bend.z)) * visible;
        normal = normalize(normal + side * bend * visible * 0.75);
        // VIS-03: the joint between two bricks is a thin dark line.
        vec3 joint = (1.0 - smoothstep(0.05, 0.05 + max(0.30, pixel), near)) * on;
        line = max(joint.x, max(joint.y, joint.z)) * visible;
    }
    normal = normalize(turned(v_turn, normal));
    Plastic p = Plastic(v_color.rgb, normal, 1.0, sun_shadow(v_position, normal));
    vec3 sky = sky_color(-view);
    float fade = edge_fade(v_position);
#if defined(GHOST)
    p.color = mix(p.color, u_ghost.rgb, 0.72);
    p.light = 1.0;
    float rim = pow(1.0 - clamp(dot(normal, view), 0.0, 1.0), 2.0);
    // A bright line along the edges of the body, 2 pixels wide where the brick is large
    // enough: a green ghost on green ground has almost no contrast without it. The
    // line is not wider than a quarter of the smallest side and it has the color of
    // the state, so a small ghost far away stays green or red.
    vec3 to_side = min(v_local - u_body_min, u_body_max - v_local);
    float to_edge = max(min(to_side.x, to_side.y), min(max(to_side.x, to_side.y), to_side.z));
    vec3 size = u_body_max - u_body_min;
    float width = min(max(1.1, 2.0 * pixel), 0.25 * min(size.x, min(size.y, size.z)));
    float outline = 1.0 - smoothstep(0.5 * width, width, to_edge);
    vec3 light = plastic(p, view) * 0.75 + u_ghost.rgb * (0.30 + 0.9 * max(rim, line))
        + mix(u_ghost.rgb, vec3(1.0), 0.6) * 0.85 * outline;
    float cover = u_ghost.a * mix(0.82, 1.0, max(max(rim, line), outline));
    o_color = vec4(light * cover, cover);
#elif defined(GLASS)
    vec4 body = glass(p, view, v_color.a, round_edge);
    o_color = body * (1.0 - fade);
#else
    p.color *= 1.0 - 0.45 * line;
    p.gloss *= 1.0 - 0.6 * line;
    o_color = vec4(mix(plastic(p, view), sky, fade), 1.0);
#endif
}
