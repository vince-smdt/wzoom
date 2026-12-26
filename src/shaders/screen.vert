#version 300 es

// Position on the screen: (0, 0) is the top left, (1, 1) the bottom right.
out vec2 screen_position;

void main() {
    // Vertices 0 to 3 are the top left, top right, bottom left and bottom right corners.
    screen_position = vec2(gl_VertexID % 2, gl_VertexID / 2);

    // OpenGL screen coordinates go from -1 to 1, with y pointing up.
    gl_Position = vec4(screen_position.x * 2.0 - 1.0, 1.0 - screen_position.y * 2.0, 0.0, 1.0);
}
