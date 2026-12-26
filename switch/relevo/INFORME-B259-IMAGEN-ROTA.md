# Informe: imagen rota y ajustes del usuario con la b259 · 25/12/2026

**Estado: pausado por decisión del usuario. La causa no está confirmada. La b259 sigue sin aprobar; para jugar, la b257.**

## 1. Imagen rota en el refugio

- **Dónde:** `coc Vault3b`, tercera pasada de una serie de medición en interiores, unos 4 minutos y medio después de arrancar.
- **Qué se vio:** la escena tapada por bloques blancos y de colores; el HUD, intacto. En la captura siguiente, 13 s después, la imagen era normal.
- **Cómo terminó:** el usuario cerró el juego. No estaba colgado (22 y 15 FPS en las capturas) y `log.txt` no muestra errores ni cuadros detenidos.
- **Ajustes de esa pasada:** HDR, profundidad de campo, desenfoque radial, refracciones y desplazamiento del agua encendidos con `NVSW_INI`. No eran los ajustes actuales del usuario.
- **Datos propios:** la configuración, el entorno y la partida 17 quedaron idénticos.

### Qué se sabe de la causa

- **Sospecha, sin probar:** la compresión del color (`NVSW_COMPRESION`). Está encendida por defecto desde la b258; el registro de la b257 dice «no» y el de la b259, «sí». El daño son bloques y sólo en la escena.
- **En contra o sin saber:** las dos pasadas anteriores, también con compresión, terminaron la ruta, pero sin fotos: no se sabe si se vieron bien. Tampoco se sabe si falla con los ajustes actuales del usuario.
- **Idea del usuario, posible y sin probar: compresión y HDR juntos.** `textura_nativa` (`crates/wgpu-dk/src/objetos.rs`) comprime todos los destinos de color 2D que no son de cómputo, sin mirar el formato; entra también `Rgba16Float`. En los registros de la serie, ese formato aparece en la pasada con los cinco efectos y no en la de ajustes actuales. Los halos alrededor de los bloques hacen pensar que el brillo del HDR agranda el daño, aunque no sea su origen. Si `NVSW_COMPRESION=0` lo arregla, el paso siguiente sería excluir sólo ese formato (build nueva) para conservar el resto de la mejora.
- **Prueba empezada y cancelada:** sin y con compresión, con fotos. Se detuvo en el arranque de la primera pasada, por pedido del usuario. No hay ninguna foto: **no aporta nada a favor ni en contra**.

### Para retomar (sólo si el usuario lo pide)

1. b259, cuatro pasadas: `NVSW_COMPRESION` en 0, 1, 1, 0; cinco entradas al refugio en cada una, con fotos. Ruta y guion ya preparados.
2. Si falla sólo con 1, es muy probable que sea la causa: se apaga con `NVSW_COMPRESION=0` en `entorno.txt`, sin build nueva. Costo esperado: perder el +2 a +4 % que dio con la b256.
3. Si falla con 0, la causa es otra. Si no falla nunca, no queda descartada: es intermitente.

## 2. Ajustes actuales del usuario contra los anteriores

Los cinco efectos de arriba apagados (ahora) contra encendidos (antes). b259, sin cargador, CPU 1020 y GPU 460,8 MHz. **Una sola pasada de cada una**; falta el aire libre.

| Tramo | Antes (FPS) | Ahora (FPS) | Cambio |
|---|---:|---:|---:|
| casa, quieto | 37,89 | 47,33 | +24,9 % |
| salón, quieto | 38,71 | 48,95 | +26,5 % |
| Wrangler, quieto | 16,55 | 18,10 | +9,4 % |
| Gomorra, quieto | 24,77 | 28,29 | +14,2 % |
| Lucky 38, quieto | 22,70 | 25,82 | +13,7 % |
| refugio, quieto | 15,81 | 21,67 | +37,1 % |

- Más FPS en los 18 tramos: de +4,0 % (Gomorra girando) a +37,1 % (refugio quieto).
- No se midió cuánto aporta cada ajuste por separado.
- A cambio se pierden esos efectos; sin HDR el cielo se ve demasiado brillante (PROBLEMAS.md, §7).

## 3. Proyectos y mods revisados

| Qué | Conclusión |
|---|---|
| zlib Updated - NVSE | No hace falta: el port ya usa un zlib moderno (`native_inflate`), encendido por defecto. |
| Cathedral Assets Optimizer | No para los archivos originales: poca ganancia esperable y riesgo. Podría servir para mods con texturas sin comprimir. No se midió. |
| Project G.E.C.K. (Fallout 3 de Xbox 360 en Switch, AGPL) | Sólo referencia. Sus 29,6 FPS en la zona más pesada son a 480p con FSR. Ideas para estudiar: color R11G11B10 y cuarto núcleo como programa instalado. |
