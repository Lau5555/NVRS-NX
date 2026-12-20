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
- Al retomar por primera vez, la ruta principal tiene b176 y la B tiene
  b189. Empezá por el diagnóstico b189. Después de cada tanda completa
  ambas rutas deben quedar en b176. Si ya hay una tanda completa de la
  misma build, usá su resumen salvo que Lauty pida repetir.

## 2. Ejecutar una tanda

Elegí **un comando** según el objetivo. Si pide todas, seguí el orden de
la tabla mientras siga libre la consola. Cada comando crea una carpeta
nueva bajo `~/fnv/medidas/freebuff-bNNN-XXXXXXXX/` e imprime su nombre.
Dejá terminar el proceso en primer plano. Puede tardar cerca de una hora.
Si la interfaz deja de esperar, comprobá si sigue corriendo antes de reintentar.

| Tanda | Qué ejecuta | Objetivo |
|---|---|---|
| b189 | Calentamiento, fijo y recorrido con NV_SETUP_TIME | Cuantificar repeticiones dentro del cuadro |
| b190 | A=b189 y B=b190 en ABBA sin perfilador | Medir la escritura de constantes de shader |
| b191 | A=b190 y B=b191 en ABBA sin perfilador | Detectar regresiones tras actualizar Havok |

```bash
~/fnv/tools/nv-apoyo/medir-freebuff b189 consola-libre
```

```bash
~/fnv/tools/nv-apoyo/medir-freebuff b190 consola-libre
```

```bash
~/fnv/tools/nv-apoyo/medir-freebuff b191 consola-libre
```

El ejecutable usa los guiones de `~/fnv/medidas/b189-20dic/` y
`b190-20dic/`, con los módulos de `~/fnv/repos/nv-switch-b174/switch/scripts/`.
Comprueba HOME dos veces, tarjeta correcta, aplicación cerrada, mando libre,
entorno de partida y NRO estable. Sólo cambia la ruta B con el juego cerrado.
Carga Save1_Exterior, separa la salida de guardados y desactiva temporalmente
las sombras solares. No uses `corrida.py preparar`. No actives culling, perfiles
adicionales ni cambios de calidad. El valor histórico NV_CULL_COMPACT=1
equivale a apagado en estas builds.

## 3. Qué entregar a Codex

Dejá en la PC `resumen.txt`, `control.log`, `ejecucion.log` y las carpetas de
cada escena intactas. Comunicá sólo el identificador de tanda y las métricas
agregadas. No pegues los archivos completos. No mezcles calentamientos ni
uses el diagnóstico instrumentado para comparar FPS.

**b189.** Para fijo y movimiento, las filas indican llamadas, llamadas/cuadro,
porcentaje de llamadas y ms/cuadro. Informá total, geometría repetida,
geometría + shader + buffer, esa misma terna + tipo de pasada y terna
consecutiva. Las categorías se solapan. Indicá cuadros y ventanas usados.
El tiempo incluye el dibujo, no es ahorro garantizado. Movimiento se alinea
de forma aproximada con ocho ventanas de cinco segundos.

**b190 y b191.** Las ocho filas de `informe.py` contienen, en orden,
pasada, build, bloques, FPS, peor cuadro en ms, lógica en ms, dibujos/cuadro,
espera de presentación en ms, diferencia máxima media por canal frente a A1,
informes de sombras solares, CPU/GPU en MHz y errores/sin cupo de hilos.
`f` es fijo y `m` es movimiento. Conservar A1, B1, B2 y A2 por separado.
Esperar cuatro bloques de 120 cuadros en fijo y tres completos en movimiento.
Marcar cualquier diferencia de relojes, carga de dibujo, sombras o errores.
Los recorridos pueden terminar en posiciones distintas. Para b191 registrar
cierres, problemas de carga y si el recorrido terminó. No dar por verificadas
colisiones o animaciones sólo por completar un recorrido.

```text
Tanda y carpeta local
Versiones y condiciones
Fijo · resultados por pasada
Movimiento · resultados por pasada
Anomalías, pruebas pendientes y límites
Cierre · ambas rutas b176 verificadas / HOME / running=0 / attached=0 / entorno restaurado
```

## 4. Si algo falla

Sólo informar éxito si aparece la línea final de verificación de ambas rutas.
Si falla HOME, la conexión, el hash, la escena o la restauración, conservar
la carpeta, detener la secuencia y avisar a Lauty y Codex en el chat local.
Indicar la última fase confirmada y qué falta verificar. No forzar botones,
cerrar otras aplicaciones, borrar archivos ni sobrescribir un NRO desconocido.
Un fallo de comunicación por sí solo no demuestra un cierre del juego.
