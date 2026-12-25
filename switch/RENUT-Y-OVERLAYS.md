# NVRS-NX · renut Ultimate y overlays · GPT Astra · b196

Comparé el [árbol de renut](https://github.com/ChanseyIsTheBest/renut_nx_ultimate_base/tree/5c5e409a9d31c5bc54c9ab34cb32f77b2c1c6a8d)
con la copia de Descargas y NVRS-NX. El [menú actual](https://github.com/ChanseyIsTheBest/renut_nx_ultimate_base/blob/5c5e409a9d31c5bc54c9ab34cb32f77b2c1c6a8d/app/src/game_menu.cpp)
tiene más opciones que la copia local. El [historial](https://github.com/ChanseyIsTheBest/renut_nx_ultimate_base/blob/5c5e409a9d31c5bc54c9ab34cb32f77b2c1c6a8d/docs/changelog.md)
documenta aportes de varios juegos. La disponibilidad depende de cada port.
El SDK de Xbox 360 y el motor D3D9 de Fallout requieren adaptaciones distintas.

## Evaluación de las 16 funciones

| Función | Evidencia y decisión para NVRS-NX |
|---|---|
| Límite de FPS en pasos de 5 | **Útil para el menú**. Renut ofrece 30 a 60, juego y apagado. En NVRS el panel ofrece 30/40/60/libre y Device::pace acepta otros valores. Verificar el intervalo de presentación y el límite del motor juntos. Un límite no acelera una escena de 12 FPS. |
| Vibración | **Prioridad alta de controles**. Renut envía vibración desde un hilo separado para evitar bloquear el juego con llamadas HID. En engine-platform/src/xinput.rs MandoConsola::set_state descarta la intensidad. Convertir ambos motores a vibración de libnx con opción manual y parada al salir, perder foco o desconectar. |
| Logros | **Baja**. Renut obtiene nombres y eventos de Xbox. Fallout necesitaría su propia tabla de eventos y almacenamiento local. No hay integración de Galaxy en el host actual. |
| Multijugador local | **Fuera del alcance del juego base**. El inicio de sesión de invitados de renut sirve a juegos que ya admiten varios jugadores. FNV requiere lógica, cámaras e interfaz adicionales. |
| Menú durante el juego | **Ya existe**. Mantener L+R+− y los cambios individuales de b195. Resulta útil distinguir el valor guardado del que rige en esta sesión y señalar las opciones de reinicio. |
| Remapeo de cuatro mandos | **Priorizar un jugador**. Renut lee asignaciones por jugador desde TOML al iniciar y tiene opciones de disposición, Joy-Con y emparejamiento. No confirmé un editor completo para cuatro mandos en esta revisión. En NVRS interesa un perfil por dispositivo, con zonas muertas y protección del atajo del panel. |
| Opus y H.265 | **Baja**. El [instalador de renut](https://github.com/ChanseyIsTheBest/renut_nx_ultimate_base/blob/main/docs/building.md) cuenta con rutas para formatos de Xbox. Antes de convertir audio o vídeos de FNV medir espacio por formato, búsquedas, coste de decodificar y sincronía de Bink. |
| LZ4 y ZXC | **Sólo tras medir E/S**. El nombre es LZ4. Renut empaqueta por bloques para accesos aleatorios. Medir compresión adicional sobre BSA y DDS y coste de leer bloques en CPU. Excluir partidas y configuración. |
| MSAA, FXAA y SMAA | **Condicional**. El selector MSAA actual escribe iMultiSample. Verificar las muestras reales del destino. Evaluar primero FXAA antes del HUD, y después SMAA, ubicando el último pase de mundo. Medir GPU y nitidez del texto. |
| LSFG | **Postergar**. Renut emplea cómputo y sincronización extra. Con la latencia de giro actual medir primero cuadros reales y cola de presentación. Los cuadros generados no actualizan los controles. |
| MAKO, FSR 1, bilineal y vecino más próximo | **Condicional**. Ya existe blit filtrado. Verificar el muestreador y ofrecer vecino más próximo como comparación. MAKO y FSR necesitan shaders propios y margen de GPU. Separar HUD y mundo antes de bajar resolución. |
| Resolución dinámica | **Para escenas limitadas por GPU**. Tomar de renut los umbrales por modo y el margen para subir. Usar tiempo GPU por pasada, evitar oscilación y verificar profundidad y reflejos al redimensionar. El cambio de ventana de b196 no sustituye este mecanismo. |
| Predicción de shaders | **Prioridad alta para tirones**. Renut [predice variantes](https://github.com/ChanseyIsTheBest/renut_nx_ultimate_base/blob/5c5e409a9d31c5bc54c9ab34cb32f77b2c1c6a8d/tools/deko3d_variant_predict.py). El port ya guarda shaders y pipelines. Comparar faltantes en segunda visita, precalentar variantes frecuentes durante cargas y medir tiempo de arranque y peores cuadros. |
| RT en eje horizontal derecho | **Baja**. El [controlador de renut](https://github.com/ChanseyIsTheBest/renut_nx_ultimate_base/blob/5c5e409a9d31c5bc54c9ab34cb32f77b2c1c6a8d/sdk/src/input/switch/switch_input_driver.cpp#L162) usa la parte positiva del eje X del stick derecho como acelerador con input_right_stick_throttle. En Fallout el eje horizontal gira la cámara. Reservarlo para una asignación explícita y reversible. |
| Copias de guardado ante fallos | **Prioridad alta para integridad**. Estudiar el cierre de FOS y archivos asociados. En el mismo volumen conservar la generación previa, escribir temporal, cerrar, verificar y recuperar tras interrupción. Validar con partidas descartables en NV_SAVE_OUT. No asumir reemplazo atómico en libnx. |
| CPU y GPU | **Máxima prioridad de rendimiento**. Perfilar preparación del mundo y constantes por dibujo en el hilo principal. Medir barreras y esperas donde limita la GPU. El modo de cuatro núcleos de renut depende de la máscara que concede el proceso. Con 0x7 sólo hay 0–2. |

Las propuestas anteriores quedan para evaluación. No se activan perfiles gráficos ni se cambian las partidas.

## b196 · Status Monitor y ReverseNX-RT

Implementación propia para libnx y deko3d basada en el [protocolo documentado por StevensND](https://github.com/StevensND/nfsmw-nx/blob/main/docs/console-overlays.md),
el [servicio SaltyNX](https://github.com/masagrator/SaltyNX/blob/master/saltysd_proc/source/service.c)
y la [estructura del monitor](https://github.com/masagrator/Status-Monitor-Overlay/blob/master/source/Utils.hpp).
Requiere SaltyNX compatible (la guía indica 0.7.0 o posterior) y el overlay que se quiera usar.

1. En L+R+−, pestaña nv-rs, elegir Switch / bSaltyNX, guardar y reiniciar.
   En entorno.txt, NVSW_SALTYNX=1 o 0 tiene prioridad. Sin selección no se abre el servicio.
2. En log.txt buscar [overlay196]. FPS=1 y NXRT=1 indican bloques disponibles.
   Esto no confirma que el monitor ya los haya mostrado. Con rc=0x10801
   puede faltar una sesión. Sólo al arrancar, si también falla la conexión
   de control por falta de sesiones, se libera sm: temporalmente y se
   reinicializa tras el intento. No se elevan límites del proceso.
3. El juego informa cada presentación correcta, intervalos de los últimos diez
   cuadros, FPS de la última ventana de al menos un segundo, dimensiones del
   back buffer y de la salida. deko3d usa el ID de API desconocida.
   Si un cuadro tarda más de 100 ms, el monitor puede perder la señal temporalmente.
4. Opcionalmente definir NVSW_HANDHELD_SIZE o NVSW_DOCKED_SIZE en entorno.txt
   como ANCHOxALTO (320–1920 por 240–1080). Sin tamaño para ese modo se
   mantiene la ventana original. El modo efectivo sigue al sistema o a
   ReverseNX-RT. Al cambiar en vivo se redimensiona la ventana. Al reiniciar,
   si ya hay modo y tamaño, se aplican a la copia temporal de preferencias
   cuando existen iSize W/H. NVSW_RES tiene prioridad para el render.
   No se sincronizan relojes externos mediante sys-clk.
5. Freebuff debe validar por separado apertura, cierre, retorno a HOME,
   reentrada, señal sin contador interno, cambio de modo y falta de servicio.
   Comparar con perf.txt en la misma ventana. No mezclar con ABBA b193/b194.
   Verificar en hardware si el forwarder dispone de una sesión libre.

## Otras referencias (25/12)

`fnv_decomp`, `f3_decomp` y `f4_decomp` (CC0): para qué sirve cada una, en [relevo/README.md](relevo/README.md#referencias). Lo hallado en Fallout 4 está en
[PLAN-HILO-PRINCIPAL.md](PLAN-HILO-PRINCIPAL.md); buscar «Qué hace Fallout 4».
