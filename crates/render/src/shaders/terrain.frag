// The plastic of terrain blocks: seams, a brightness change, and flat images of studs
// that are too far away for a shape (VIS-07).

in vec3 v_position;
in vec3 v_local;
flat in vec3 v_normal;
flat in vec4 v_color;
flat in uint v_flags;
layout(location = 0) out vec4 o_color;

#ifdef GLASS
// More than 0: the opacity of a preview (TER-09). Its blocks have their usual color.
uniform float u_preview;
#endif

const uint TILE = 1u;
const uint UNDERSIDE = 2u;

void main() {
    vec3 view = normalize(-v_position);
    vec3 normal = v_normal;
    float away = length(v_position);
    float pixel = away * u_forward.w;
    bool tile = (v_flags & TILE) != 0u;
    bool underside = (v_flags & UNDERSIDE) != 0u;
    float light = sun_shadow(v_position, normal);
    vec3 color = v_color.rgb * block_shade(v_local - normal * 2.0);
    float gloss = tile ? 1.0 : 0.6;

    if (normal.y > 0.5 && !tile && !underside) {
        // How much of the stud is a flat image. The shape is flat at the same distance.
        float image = smoothstep(u_ranges.z, u_ranges.w, away);
        vec2 at = mod(v_local.xz, 20.0) - 10.0;
        float r = length(at);
        float soft = max(pixel * 0.7, 0.35);
        // Detail that is smaller than some pixels becomes its average.
        float detail = 1.0 - smoothstep(3.0, 9.0, pixel);
        float ring = smoothstep(5.0 - soft, 5.8, r) * (1.0 - smoothstep(6.0, 6.2 + soft, r));
        vec2 to_sun = normalize(u_to_sun.xz);
        float facing = r > 0.01 ? dot(at / r, to_sun) : 0.0;
        // The shadow that the stud puts on the block.
        vec2 back = at + u_to_sun.xz / u_to_sun.y * 2.4;
        float shade = (1.0 - smoothstep(6.0 - soft, 6.0 + soft, length(back)))
            * smoothstep(6.0 - soft, 6.0 + soft, r);
        light *= 1.0 - image * mix(0.10, shade * 0.9, detail);
        color *= 1.0 + image * detail * ring * facing * 0.35;
        gloss = mix(gloss, 0.35, image);
    }
    if (u_options.x > 0.5 && !tile && !underside) {
        // UI-04: thin lines between blocks, on the two axes along the face.
        vec3 near = abs(mod(v_local + CELL * 0.5, CELL) - CELL * 0.5) + abs(normal) * 100.0;
        float d = min(near.x, min(near.y, near.z));
        float width = max(0.35, pixel * 0.6);
        float line = (1.0 - smoothstep(width * 0.5, width * 1.4, d)) * min(0.35 / width, 1.0);
        color *= 1.0 - 0.55 * line;
        gloss *= 1.0 - line;
    }

    Plastic p = Plastic(color, normal, gloss, light);
    float fade = edge_fade(v_position);
#ifdef GLASS
    float rim = 0.0;
    vec4 body = glass(p, view, u_preview > 0.0 ? u_preview : v_color.a, rim);
    o_color = body * (1.0 - fade);
#else
    o_color = vec4(mix(plastic(p, view), sky_color(-view), fade), 1.0);
#endif
}
