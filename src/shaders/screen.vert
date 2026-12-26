#version 300 es

uniform vec2 screen_size;

// Position in pixels, from the top left of the screen.
out vec2 position;

void main() {
    // Vertices 0 to 3 are the top left, top right, bottom left and bottom right corners.
    vec2 corner = vec2(gl_VertexID % 2, gl_VertexID / 2);
    position = corner * screen_size;

    // OpenGL screen coordinates go from -1 to 1, with y pointing up.
    gl_Position = vec4(corner.x * 2.0 - 1.0, 1.0 - corner.y * 2.0, 0.0, 1.0);
}
