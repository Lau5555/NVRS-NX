// El shader fijo de la 3.2b/3.2c: posición y UV del vértice, la matriz y el tinte desde el uniform
// buffer. Se compila con UAM en la PC durante el build (deko3d/bin/uam), nunca en la consola.
#version 450
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec2 a_uv;
layout(location = 0) out vec2 v_uv;
layout(location = 1) out vec4 v_tinte;

layout(std140, binding = 0) uniform Constantes {
    mat4 mvp;
    vec4 tinte;
};

void main() {
    v_uv = a_uv;
    v_tinte = tinte;
    // Bloque 45: la variable es sólo el z. El 43 y el 44, con la escala 1/640 x 1/363, salieron
    // negros con los dos signos de la Y, así que lo que queda distinto contra el 42 (que sí pintó
    // 103.092 px) es esta escala y el z 0.5. Acá el z vuelve al 0.0 del 42 y la escala se mantiene.
    // El UBO sigue declarado y bindeado sin usarse.
    gl_Position = vec4(a_pos.x / 640.0, a_pos.y / 363.0, 0.0, 1.0);
}
