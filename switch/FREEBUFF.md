# Freebuff · mediciones de NVRS-NX en Switch

> **Documento histórico.** El estado vigente está en [relevo/README.md](relevo/README.md).

Tu tarea es medir las builds indicadas por el usuario y dejar resultados para Codex.
Usá el ejecutable local de esta PC. Codex se encarga del código, Git, CI y
las decisiones de rendimiento. No edites el repositorio ni los guiones.
No envíes registros, capturas, partidas o datos privados al chat ni a terceros.

## 1. Antes de usar la consola

Este comando sólo lee la PC y verifica los SHA-256 de los artefactos.

```bash
~/fnv/tools/nv-apoyo/medir-freebuff estado
```

- Esperá un aviso vigente del usuario de que la Switch está libre **para pruebas**.
  Si sólo autoriza subir archivos, no abras el juego. Si vuelve a usarla,
  no inicies otra tanda. No interrumpas una transferencia de NRO.
- Confirmá que Codex no esté midiendo en paralelo. Una sola tanda por vez.
  Conviene tener la consola cargando. No cambies relojes, brillo ni INI.
- Se necesita b176 para restaurar y todas las builds de la fila elegida en
  estado OK. Si falta una, marcá esa tanda pendiente. No descargues otra
  versión como sustituto ni lances compilaciones.
- El 20/12 el usuario encargó a Freebuff la ejecución de las pruebas en consola.
  La ABBA b190/b191 ya se completó y se analizó. Los datos finales están en
  `~/fnv/medidas/freebuff-swkit-b191-jYJKv1QW`; b191 quedó unos puntos
  porcentuales por debajo de b190 en fijo y recorrido. b176 sigue como
  referencia estable y b194 todavía no se ha probado en hardware.

## 2. Tanda pausada · b193 contra b194

**No iniciar otra ABBA con la secuencia actual.** En `8wETuW0C` el
calentamiento de b193 terminó el recorrido y HOME volvió a fallar pese a
la desconexión temprana. No hubo A1. Ver
`~/fnv/medidas/diag-cierre-b193-21dic/informe-codex.md`.
Retomar sólo después de validar el cierre en b193 con una prueba aislada
y condiciones nuevas. Los pasos siguientes quedan como referencia.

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

### Cierre con desconexión temprana · 21/12

Freebuff verificó el cierre en b176 tras soltar el mando virtual justo
después de A en HOME. El informe está en
`~/fnv/medidas/prueba-desconexion-temprana-21dic/informe-codex.md`.
En el menú de b176 probó una dirección antes de HOME. El resultado
confirma esa secuencia una vez. No aísla la causa ni valida b193/b194.

Al reanudar, comprobar el aviso vigente de consola libre, HOME dos veces,
b176 en ambas rutas, entorno base y ausencia de comandos.
El guion ahora envía detachController inmediatamente después de A en
cada arranque. Registra el tiempo y el foco observado a continuación.
No enviar DDOWN ni tocar el mando. La carga de Save1_Exterior es automática.
El primer calentamiento b193 es la prueba del cierre en juego. El guion
envía HOME una vez y espera el cambio de foco. Sólo sigue con X y A si
verifica B suspendida y el diálogo con Cerrar seleccionado. Ante un fallo,
detenerse y registrar la línea de detach temprano y las de cierre.
No repetir una recuperación anterior ni reiniciar la consola.

El [inputState del kit](https://github.com/SebasKitten/nx-autodev/blob/v0.9.0/sysmodule/sys-botbase/source/autodev_ext.h#L1147-L1171)
combina portátil y jugadores 1 a 8. Un bit activo no identifica al jugador.
El port lee portátil y jugador 1. La asignación es una hipótesis.

### Medición b193/b194

Una vez habilitada la tanda, ejecutar desde el repo. b195 a b198 quedan fuera de la comparación.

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
pantalla. Mantener el foco en el primer giro tras disparar que el usuario mostró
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
la carpeta, detener la secuencia y avisar al usuario y Codex en el chat local.
Indicar la última fase confirmada y qué falta verificar. No forzar botones,
cerrar otras aplicaciones, borrar archivos ni sobrescribir un NRO desconocido.
Un fallo de comunicación por sí solo no demuestra un cierre del juego.

Si una pasada nueva quedó interrumpida, conservar la carpeta original.
Tras el cierre manual y la confirmación de HOME libre, revisar primero si
hace falta restaurar. Sólo para la pasada afectada, usar la opción
`abba_swkit.py b194 --restaurar RUTA_ABSOLUTA_DE_LA_PASADA` desde una
carpeta de trabajo nueva con SWITCH_HOST verificado. La opción comprueba
el entorno contra las copias de esa tanda y verifica el NRO principal y B.
No usarla cuando ya se confirmó la restauración.
