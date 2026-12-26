#version 300 es
precision highp float;

const vec3 BLACK = vec3(0.0);
const vec3 WHITE = vec3(1.0);

// In logical pixels.
const float LINE_WIDTH = 1.5;
const float BORDER_WIDTH = 0.75;
const float GAP_AROUND_PIXEL = 8.0;

// In physical pixels.
const float ROUNDING_TOLERANCE = 0.01;

uniform sampler2D image;
uniform sampler2D label;

// Color around the image.
uniform vec3 background_color;

// Physical pixels per logical pixel.
uniform float scale;

uniform bool flashlight_visible;
uniform bool crosshair_visible;
uniform bool label_visible;

// In physical pixels.
uniform vec2 image_top_left;
uniform vec2 image_size;
uniform vec2 flashlight_center;
uniform float flashlight_radius;
uniform vec2 crosshair_center;
uniform float crosshair_pixel_size;
uniform vec2 label_top_left;
uniform vec2 label_size;

// Darkness ratio outside the circle, from 0 to 1.
uniform float flashlight_darkness;

// In physical pixels, from the top left of the screen.
in vec2 position;
out vec4 color;

float to_physical(float logical) {
    return floor(logical * scale + 0.5);
}

vec3 image_or_background() {
    vec2 image_position = (position - image_top_left) / image_size;
    bool inside = image_position == clamp(image_position, 0.0, 1.0);
    vec3 image_color = texture(image, image_position).rgb;
    return inside ? image_color : background_color;
}

// Darkens the area outside the circle, with a smooth edge 2 pixels wide.
vec3 with_flashlight(vec3 background) {
    float from_edge = distance(position, flashlight_center) - flashlight_radius;
    return mix(background, BLACK, flashlight_darkness * smoothstep(-1.0, 1.0, from_edge));
}

// White lines with a black border, visible on any color.
vec3 with_crosshair(vec3 background) {
    float line_width = to_physical(LINE_WIDTH);
    vec2 from_center = abs(position - crosshair_center);
    float from_lines = min(from_center.x, from_center.y) - line_width / 2.0 + ROUNDING_TOLERANCE;
    float from_pixel = max(from_center.x, from_center.y) - crosshair_pixel_size / 2.0;

    float from_white = 1e9;
    if (from_pixel > to_physical(GAP_AROUND_PIXEL)) {
        from_white = from_lines;
    } else if (crosshair_pixel_size > 0.0 && from_pixel > 0.0) {
        from_white = from_pixel - line_width;
    }

    if (from_white < 0.0) return WHITE;
    if (from_white < to_physical(BORDER_WIDTH)) return BLACK;
    return background;
}

vec3 with_label(vec3 background) {
    vec2 label_position = position - label_top_left;
    bool inside = label_position == clamp(label_position, vec2(0.0), label_size);
    return inside ? texelFetch(label, ivec2(label_position), 0).rgb : background;
}

void main() {
    vec3 result = image_or_background();
    if (flashlight_visible) result = with_flashlight(result);
    if (crosshair_visible) result = with_crosshair(result);
    if (label_visible) result = with_label(result);
    color = vec4(result, 1.0);
}
