#version 300 es

// Position in the image: (0, 0) is the top left, (1, 1) the bottom right.
out vec2 image_position;

void main() {
    // Vertices 0 to 3 are the top left, top right, bottom left and bottom right corners.
    image_position = vec2(gl_VertexID % 2, gl_VertexID / 2);

    // OpenGL screen coordinates go from -1 to 1, with y pointing up.
    gl_Position = vec4(image_position.x * 2.0 - 1.0, 1.0 - image_position.y * 2.0, 0.0, 1.0);
}
