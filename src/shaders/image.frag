#version 300 es
precision highp float;

uniform sampler2D image;

in vec2 image_position;
out vec4 color;

void main() {
    color = vec4(texture(image, image_position).rgb, 1.0);
}
