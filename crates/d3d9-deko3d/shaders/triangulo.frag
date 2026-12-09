// El fragment shader: la textura del slot 0 (imagen + sampler) por el tinte del uniform buffer.
#version 450
layout(location = 0) in vec2 v_uv;
layout(location = 1) in vec4 v_tinte;
layout(location = 0) out vec4 o_color;

layout(binding = 0) uniform sampler2D u_tex;

void main() {
    // Bloque 39: la variable es la salida del fragment. Devuelve magenta constante, sin textura ni
    // tinte, para separar "se rasteriza algún fragmento de ese Draw" de "el muestreo de la uv o la
    // textura está roto": un fragmento pintado sale magenta venga como venga la uv, la textura o la
    // `mvp` (que queda en la escala del 38). Alfa en 1, como el bloque 30.
    o_color = vec4(1.0f, 0.0f, 1.0f, 1.0f);
}
