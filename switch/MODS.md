# Mods en la Switch

Cómo instalarlos, cuáles se probaron y cuánto pesan. Vale desde la b261 (26/12/2026). **En la b260 no actives mods de carpeta: el juego se cierra al abrir.**

## Instalar un mod

1. Cerrá el juego y hacé una copia de tus partidas.
2. Descomprimí el mod en la PC.
3. En la SD, creá la carpeta `mods` **al lado de `Data`**, no adentro.
4. Poné cada mod en su propia carpeta, con lo que iría dentro de `Data`:

   ```
   (carpeta del juego)/
   ├── Data/
   └── mods/
       └── The Living Desert/
           ├── (archivos .esp o .esm)
           ├── (archivos .bsa)
           └── Config/
   ```

5. Abrí el juego y entrá en **Mods**, en el menú principal. Un mod nuevo aparece apagado (en gris).
6. Activalo y esperá el aviso «Mods saved».
7. Cerrá el juego y volvé a abrirlo: los cambios valen desde el arranque siguiente.

Nada se copia dentro de `Data`: para sacar un mod alcanza con apagarlo.

### Botones de la página Mods

Van por posición, como en el resto del juego.

| Botón de la Switch | Qué hace |
|---|---|
| B (abajo) | Activa o desactiva |
| Y (izquierda) | Sube el mod en la lista |
| X (arriba) | Baja el mod en la lista |
| A (derecha) | Vuelve |

Si dos mods cambian lo mismo, gana el que está **más abajo**. La pestaña «Mods» del menú rápido maneja la misma lista.

## Qué funciona

| Contenido | ¿Sirve? |
|---|---|
| `.esp`, `.esm`, `.bsa` | Sí |
| Texturas, modelos, sonidos y menús sueltos | Sí |
| Mods que piden sólo xNVSE, JIP LN NVSE o UI Organizer | Pueden funcionar: ya vienen incluidos. No copies sus `.dll` |
| Otros `.dll` (complementos de NVSE) | No |
| Programas `.exe` y parches | No corren en la consola; hay que usarlos antes, en la PC |
| Instaladores con opciones (FOMOD) | No se abren en la consola: elegí las opciones en la PC y copiá sólo los archivos finales |

## Cuidados

- Instalá de a uno y probalo antes de sumar otro.
- Revisá en la página del mod qué DLC y qué otros mods pide.
- No apagues un mod con el que ya guardaste: esa partida puede romperse.
- Si el juego no abre, poné `NVSW_MODS=0` en `entorno.txt`: arranca sin la carpeta `mods`. Para volver a usarla, sacá esa línea.

## Rendimiento

- **Bajo:** casi no agrega trabajo.
- **Medio:** puede notarse en lugares cargados.
- **Fuerte:** agrega mucho trabajo; se esperan bajones.

**Todavía no se midió ningún mod con y sin él en el mismo recorrido.** Los niveles son una estimación por lo que cada mod agrega, y pueden cambiar al medir.

### Probados en la consola

| Mod | Intensidad | Resultado |
|---|---|---|
| **The Living Desert 2.7.3** | **Fuerte** (estimado) | Abre, carga y aparecen sus personajes (b261). Agrega unos 1.167 personajes y criaturas. En esa sesión, el exterior marcó casi siempre entre 20 y 36 FPS, con bajones a 10–15 al llegar al Puesto del Mojave; no se sabe cuánto es por el mod. Pide los cuatro DLC de historia y Gun Runners' Arsenal. Falta una partida larga. |
| **JWH Enhanced** | Sin clasificar | Estaba activo en esa misma sesión, instalado en `Data`, y el juego abrió. No se revisó qué cambia ni cuánto pesa. |

### Revisados en la PC, sin probar en la consola

| Mod | Intensidad | Qué se sabe |
|---|---|---|
| **Vanilla BSAs Patcher** | Bajo (estimado) | Descomprime archivos del juego. Descomprimir uno de ellos (`Textures2`) dio cerca de +1 % y los mismos tirones. |
| **Ultimate Edition ESM Fixes Remastered** | Medio (estimado) | Podría bajar tirones al cambiar de zona, pero deja unos 2.450 personajes y criaturas más siempre cargados. Cambia miles de datos: sólo con una copia de la partida. |

### Para calcular otros mods

| Intensidad | Tipo de mod |
|---|---|
| Bajo | Textos, precios, recetas, arreglos chicos, un arma o una armadura |
| Medio | Lugares nuevos, misiones, interfaz, texturas de tamaño parecido al original |
| Fuerte | Muchos personajes o enemigos, más pasto u objetos, texturas 2K/4K, scripts que corren todo el tiempo |

## Sumar un mod a la lista

Anotá nombre y versión, build, si abre y carga, y los FPS en el mismo recorrido **con y sin** el mod.
