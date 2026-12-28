// OBJ-03 and G-04: the floor of the studio at height 0.
uniform vec3 u_offset;
uniform vec4 u_area;
out vec3 v_position;
out vec2 v_floor;
void main() {
    vec2 at = vec2((gl_VertexID & 1) == 0 ? -1.0 : 1.0, gl_VertexID < 2 ? -1.0 : 1.0);
    v_floor = u_area.xy + at * u_area.z;
    v_position = vec3(v_floor.x, 0.0, v_floor.y) + u_offset;
    gl_Position = u_view_projection * vec4(v_position, 1.0);
}
