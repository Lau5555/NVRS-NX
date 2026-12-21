# Freebuff · mediciones de NVRS-NX en Switch

Tu tarea es medir las builds indicadas por Lauty y dejar resultados para Codex.
Usá el ejecutable local de esta PC. Codex se encarga del código, Git, CI y
las decisiones de rendimiento. No edites el repositorio ni los guiones.
No envíes registros, capturas, partidas o datos privados al chat ni a terceros.

## 1. Antes de usar la consola

Este comando sólo lee la PC y verifica los SHA-256 de los artefactos.

```bash
~/fnv/tools/nv-apoyo/medir-freebuff estado
```

- Esperá un aviso vigente de Lauty de que la Switch está libre **para pruebas**.
  Si sólo autoriza subir archivos, no abras el juego. Si vuelve a usarla,
  no inicies otra tanda. No interrumpas una transferencia de NRO.
- Confirmá que Codex no esté midiendo en paralelo. Una sola tanda por vez.
  Conviene tener la consola cargando. No cambies relojes, brillo ni INI.
- Se necesita b176 para restaurar y todas las builds de la fila elegida en
  estado OK. Si falta una, marcá esa tanda pendiente. No descargues otra
  versión como sustituto ni lances compilaciones.
- El 20/12 Lauty encargó a Freebuff la ejecución de las pruebas en consola.
  La ABBA b190/b191 ya se completó y se analizó. Los datos finales están en
  `~/fnv/medidas/freebuff-swkit-b191-jYJKv1QW`; b191 quedó unos puntos
  porcentuales por debajo de b190 en fijo y recorrido. b176 sigue como
  referencia estable y b194 todavía no se ha probado en hardware.

## 2. Próxima tanda de Freebuff · b193 contra b194

Tras la actualización de Atmosphère la consola usa nx-autodev 0.9.0
por el puerto 6000. El comando antiguo `medir-freebuff estado` sigue
sirviendo para verificar binarios locales. Las rutinas de consola antiguas
necesitan sys-agent y no corresponden a esta instalación. No usar FTP 5000.

Con aviso vigente de consola libre, cargando en portátil, cerrar Status
Monitor, dejar HOME sin aplicación y seleccionar la tarjeta B en primer
lugar. Usar la IP vigente de la Switch en SWITCH_HOST. El comando toma
por defecto la IP de la configuración local de sysagent.py si coincide
con la consola. Verificarla antes de empezar.

```bash
cd ~/fnv/repos/nv-switch-b174
export SWITCH_HOST="${SWITCH_HOST:-$(PYTHONPATH=switch/scripts python3 -B -c 'import corrida; print(corrida.IP)')}"
python3 ~/fnv/tools/nx-autodev-0.9.0/tools/swkit.py info --expect-kit 0.9.0
```

Confirmar en la PC que es la consola esperada, sin título activo, sin
alerta ni otra sesión. Mantener la variable del paso anterior.

CI compiló b193 y b194. Están en `~/fnv/nro/b193/` y
`~/fnv/nro/b194/`. La única entrada de la tanda es b194; el guion deriva
b193 como control inmediato. Si falta un artefacto, no iniciar ni sustituirlo
por otra build.

El primer intento `freebuff-swkit-b194-30Sp7AZ9` se detuvo antes de A1.
La copia de B coincide por SHA-256 con b191. El guion admite esa versión
verificada sólo al instalar A1 de esta tanda. Repetir desde un directorio
nuevo mediante el comando de abajo, sin otra sesión activa. La ruta principal
debe seguir en b176. Confirmar la restauración de ambas rutas al terminar.
b195 y b196 quedan fuera de esta comparación.

El segundo intento `freebuff-swkit-b194-rQRooWua` llegó al exterior en
warmb193m y falló en el cierre. La restauración quedó sin confirmar.
Si ya se verificaron HOME, entorno original, ausencia de comandos y ambas
rutas en b176, omitir la recuperación. Mientras haya un título activo o
una sesión en curso, detenerse. No intentar un cierre a ciegas.

Sólo para recuperar esa pasada, tras los controles del punto 1 y con
HOME libre y tarjeta B seleccionada, usar una carpeta nueva. El comando
comprueba los archivos de la pasada, el entorno en SD, la ruta principal
y el hash de B. Sólo retira comandos idénticos a los de la prueba.
Conserva las capturas y las partidas. No lanza el juego.

```bash
(
    set -eu
    destino=$(mktemp -d "$HOME/fnv/medidas/recuperar-b194-XXXXXXXX")
    cd "$destino"
    python3 -Bu "$HOME/fnv/repos/nv-switch-b174/switch/scripts/perf/abba_swkit.py" b194 \
        --restaurar "$HOME/fnv/medidas/freebuff-swkit-b194-rQRooWua/warmb193m"
)
```

Con la restauración confirmada y la consola disponible, iniciar la tanda
desde el repositorio.

```bash
bash switch/scripts/perf/medir-swkit.sh b194 consola-libre
```

El guion guarda todo en `~/fnv/medidas/freebuff-swkit-b194-XXXXXXXX`.
No iniciar otro si la interfaz deja de esperar. Revisar `ejecucion.log`.
Puede demorar una hora o más. El adaptador usa las referencias locales de
`~/fnv/medidas/b190-20dic/` y verifica las lecturas de SD. Sólo cambia
el NRO de la ruta B. A=b193, B=b194. Descarta calentamientos y mide fijo
y recorrido en orden ABBA. Usa Save1_Exterior, NV_SAVE_OUT aislado y
NV_SUN_SHADOWS=0. Registra también las ventanas `pad173`; sirven para cruzar
lectura XInput y presentación con los giros, pero no miden el píxel de la
pantalla. Mantener el foco en el primer giro tras disparar que Lauty mostró
en el clip interior. No usar `corrida.py preparar`, editar INI ni escribir
sobre partidas. Esta tanda no verifica colisiones, pendientes ni animaciones;
si b194 arranca y completa el recorrido, planear esa comprobación aparte.

## 3. Qué entregar a Codex

Dejá en la PC `resumen.txt`, `ejecucion.log` y las carpetas de
cada escena intactas. Comunicá sólo el identificador de tanda y las métricas
agregadas. No pegues los archivos completos. No mezcles calentamientos ni
uses el diagnóstico instrumentado para comparar FPS.

**b189.** Para fijo y movimiento, las filas indican llamadas, llamadas/cuadro,
porcentaje de llamadas y ms/cuadro. Informá total, geometría repetida,
geometría + shader + buffer, esa misma terna + tipo de pasada y terna
consecutiva. Las categorías se solapan. Indicá cuadros y ventanas usados.
El tiempo incluye el dibujo, no es ahorro garantizado. Movimiento se alinea
de forma aproximada con ocho ventanas de cinco segundos.

**b193 y b194.** Las ocho filas de `informe.py` contienen, en orden,
pasada, build, bloques, FPS, peor cuadro en ms, lógica en ms, dibujos/cuadro,
espera de presentación en ms, diferencia máxima media por canal frente a A1,
informes de sombras solares, CPU/GPU en MHz y errores/sin cupo de hilos.
`f` es fijo y `m` es movimiento. Conservar A1, B1, B2 y A2 por separado.
Esperar cuatro bloques de 120 cuadros en fijo y tres completos en movimiento.
Marcar cualquier diferencia de relojes, carga de dibujo, sombras o errores.
Los recorridos pueden terminar en posiciones distintas. Registrar cierres,
problemas de carga y si el recorrido terminó. No dar por verificadas colisiones
o animaciones sólo por completar un recorrido.

Para los giros, desde el repo ejecutar `python3 -B switch/scripts/perf/giros_abba.py RUTA_DE_LA_TANDA`.
Usa sólo latido.txt y las ventanas cuyo contador perf cae dentro del recorrido.
Los tres tramos del pico son HID a lectura, lectura a envío y envío a retorno,
en ms. El borde de una ventana puede incluir muestras fuera del recorrido.
No se mide el tiempo hasta que cambia el píxel.

```text
Tanda y carpeta local
Versiones y condiciones
Fijo · resultados por pasada
Movimiento · resultados por pasada
Anomalías, pruebas pendientes y límites
Cierre · ambas rutas b176 verificadas / HOME / sin aplicación / detachController enviado (sin confirmación de attached) / entorno restaurado
```

## 4. Si algo falla

Sólo informar éxito si aparece la línea final de verificación de ambas rutas.
Si falla HOME, la conexión, el hash, la escena o la restauración, conservar
la carpeta, detener la secuencia y avisar a Lauty y Codex en el chat local.
Indicar la última fase confirmada y qué falta verificar. No forzar botones,
cerrar otras aplicaciones, borrar archivos ni sobrescribir un NRO desconocido.
Un fallo de comunicación por sí solo no demuestra un cierre del juego.
