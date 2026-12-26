#version 300 es
precision highp float;

const vec3 BACKGROUND = vec3(32.0 / 255.0);
const vec3 BLACK = vec3(0.0);

uniform sampler2D image;

// As fractions of the screen.
uniform vec2 image_top_left;
uniform vec2 image_size;

// In pixels.
uniform vec2 screen_size;
uniform vec2 flashlight_center;
uniform float flashlight_radius;

// Darkness ratio outside the circle, from 0 to 1.
uniform float flashlight_darkness;

in vec2 screen_position;
out vec4 color;

vec3 image_or_background() {
    vec2 image_position = (screen_position - image_top_left) / image_size;
    bool inside = image_position == clamp(image_position, 0.0, 1.0);
    return inside ? texture(image, image_position).rgb : BACKGROUND;
}

// 0 inside the flashlight, 1 outside, with a smooth edge 2 pixels wide.
float outside_flashlight() {
    float from_edge = distance(screen_position * screen_size, flashlight_center) - flashlight_radius;
    return smoothstep(-1.0, 1.0, from_edge);
}

void main() {
    float darkness = flashlight_darkness * outside_flashlight();
    color = vec4(mix(image_or_background(), BLACK, darkness), 1.0);
}
