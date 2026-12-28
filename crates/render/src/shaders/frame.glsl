// The values of one frame. `gl/frame.rs` has the same layout.
layout(std140) uniform Frame {
    mat4 u_view_projection;
    // From camera-relative positions to each shadow map: x, y and depth from 0 to 1.
    mat4 u_shadow_matrix[3];
    // The size of a pixel of each shadow map in LDU. w: the width of a map in pixels.
    vec4 u_shadow_texel;
    // The axes of the camera. right and up have half of the image size at a distance of 1.
    vec4 u_right;
    vec4 u_up;
    // w: the size of a pixel at a distance of 1.
    vec4 u_forward;
    vec4 u_to_sun;
    vec4 u_sun;
    vec4 u_ambient_up;
    vec4 u_ambient_down;
    // w: the brightness of the stars.
    vec4 u_zenith;
    // w: the brightness of the sun disc.
    vec4 u_horizon;
    // w: the light around the sun disc.
    vec4 u_below;
    // x, y: where the world fades (G-16). z, w: where studs become flat (VIS-07).
    vec4 u_ranges;
    // x: block seams (UI-04). y: alternating colors (UI-05). z, w: the image in pixels.
    vec4 u_options;
    // The palette, linear. w: the opacity.
    vec4 u_palette[11];
};
