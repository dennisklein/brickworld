// Removes the noise of the contact shading. It does not mix near and distant points.
in vec2 v_uv;
layout(location = 0) out vec4 o_color;
uniform sampler2D u_image;
uniform vec2 u_step;

float distance_of(vec4 value) {
    return value.g * 255.0 + value.b;
}

void main() {
    vec4 middle = texture(u_image, v_uv);
    float z = distance_of(middle);
    float sum = middle.r, weight = 1.0;
    for (int i = -3; i <= 3; i++) {
        if (i == 0) continue;
        vec4 value = texture(u_image, v_uv + u_step * float(i));
        float w = max(0.0, 1.0 - abs(distance_of(value) - z) / (0.06 + z * 0.02));
        w *= 1.0 - abs(float(i)) * 0.18;
        sum += value.r * w;
        weight += w;
    }
    o_color = vec4(sum / weight, middle.gb, 1.0);
}
