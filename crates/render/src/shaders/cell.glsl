// UI-05: a small random change of brightness, the same for all parts of one block.

// The cell of the mesh origin, as numbers that are not too large.
uniform ivec3 u_cell;

const vec3 CELL = vec3(20.0, 8.0, 20.0);

float block_shade(vec3 inside) {
    if (u_options.y == 0.0) return 1.0;
    uvec3 c = uvec3(ivec3(floor(inside / CELL)) + u_cell);
    uint h = c.x * 1664525u + c.y * 22695477u + c.z * 1103515245u;
    h = (h ^ (h >> 15)) * 2654435761u;
    h ^= h >> 13;
    return 0.90 + 0.17 * float(h & 255u) / 255.0;
}
