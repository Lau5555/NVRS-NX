# Reglas del port (guía adaptada de `rebasing-a-port-prompt.md` de renut_nx_ultimate_base)

1. **Bases:** phaseone main (que contiene slaterain main). En cada sync entran **todos** sus commits, sin elegir.
   Lo que la Switch no quiere se apaga con su interruptor y su motivo en `upstream-sync.md`; no se saca.
2. **Rebase, no mezcla de proyectos:** el árbol es el de la base; lo del port son injertos con nombre
   (`inventario.md`). Un conflicto lo gana la forma de la base.
3. **Imagen idéntica por defecto:** cada build se compara con capturas contra la anterior. Lo que cambie la imagen
   va detrás de un interruptor y lo decide el usuario.
4. **La consola decide el rendimiento:** escena fija, A/B en orden ABBA, dos corridas de cada build. La PC sólo
   propone candidatos.
5. **Sacar trabajo antes que moverlo** a otro hilo o núcleo.
6. **Sin overclock**, ni de CPU ni de GPU. Meta: 30 FPS estables a frecuencia de fábrica.
7. **Consola:** sólo con el usuario fuera de ella (HOME dos veces seguidas), capturas en cada medición, sin tocar
   partidas ni `FalloutPrefs.ini` del usuario.
8. **CI con `jobs=1`**; nada de `cargo check -p engine-typed` local (se queda sin memoria).
9. **PGO:** antes de un release, avisar y esperar respuesta.
10. **Arreglos generales** (no de la Switch): se anotan para mandarlos a phaseone como PR, sólo con el OK del usuario.
11. **Nada se publica** con datos personales; commits con la dirección noreply.
