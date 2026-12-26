#version 300 es
precision highp float;

const vec3 BACKGROUND = vec3(32.0 / 255.0);
const vec3 BLACK = vec3(0.0);
const vec3 WHITE = vec3(1.0);

// In pixels.
const float OUTLINE_WIDTH = 2.0;
const float CROSSHAIR_WIDTH = 2.0;
const float BORDER_WIDTH = 1.0;
const float GAP_AROUND_PIXEL = 12.0;
const float ROUNDING_TOLERANCE = 0.01;

uniform sampler2D image;
uniform sampler2D label;

// As fractions of the screen.
uniform vec2 image_top_left;
uniform vec2 image_size;

// In pixels.
uniform vec2 screen_size;
uniform vec2 flashlight_center;
uniform float flashlight_radius;
uniform vec2 crosshair_center;
uniform float crosshair_pixel_size;
uniform vec2 label_top_left;
uniform vec2 label_size;

// Darkness ratio outside the circle, from 0 to 1.
uniform float flashlight_darkness;

uniform bool crosshair_visible;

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

// White lines with a black border, visible on any color.
vec3 with_crosshair(vec3 background) {
    vec2 from_center = abs(screen_position * screen_size - crosshair_center);
    float from_lines = min(from_center.x, from_center.y) - CROSSHAIR_WIDTH / 2.0 + ROUNDING_TOLERANCE;
    float from_pixel = max(from_center.x, from_center.y) - crosshair_pixel_size / 2.0;

    float from_white = 1e9;
    if (from_pixel > GAP_AROUND_PIXEL) {
        from_white = from_lines;
    } else if (crosshair_pixel_size > 0.0 && from_pixel > 0.0) {
        from_white = from_pixel - OUTLINE_WIDTH;
    }

    if (from_white < 0.0) return WHITE;
    if (from_white < BORDER_WIDTH) return BLACK;
    return background;
}

vec3 with_label(vec3 background) {
    vec2 label_position = screen_position * screen_size - label_top_left;
    bool inside = label_position == clamp(label_position, vec2(0.0), label_size);
    return inside ? texelFetch(label, ivec2(label_position), 0).rgb : background;
}

void main() {
    float darkness = flashlight_darkness * outside_flashlight();
    vec3 result = mix(image_or_background(), BLACK, darkness);
    if (crosshair_visible) result = with_crosshair(result);
    color = vec4(with_label(result), 1.0);
}
