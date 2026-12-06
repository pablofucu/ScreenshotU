# Juego primero: la app en silencio y el PC para el juego

Ramas de Unificador: **AES** (parte A, app en silencio) y **MP** (parte B, modo partida; su investigación espera a la medición de AES). Plan del 6-dic-2026.

## Por qué

Dos objetivos, en este orden:

- **A. La app no se nota.** Con un juego abierto, el consumo de la app (CPU, RAM, VRAM, disco) tiene que ser mínimo
  o nulo, sin perder el atajo del menú sobre el juego, los avisos de logros ni las capturas.
- **B. El PC entero para el juego.** La app prepara el sistema al empezar la partida (aparta lo que estorba, da
  prioridad al juego, libera RAM y VRAM) y lo deja todo como estaba al terminar.

A va primero: es lo que depende solo de nosotros y su medición sirve de base para B.

## El equipo (visto el 6-dic)

- Ryzen 7 5800X (16 hilos), **16 GB de RAM**, **RTX 3070 con 8 GB de VRAM**, más el adaptador virtual de
  SudoMaker (pantalla virtual para el streaming). RAM y VRAM son justas para juegos actuales: aquí está la ganancia.
- Plan de energía: «Máximo rendimiento» ya activo.
- **Modo Juego de Windows desactivado** (`AutoGameModeEnabled = 0`).
- VRAM dedicada en un momento con Eden abierto y la app cerrada (contador `GPU Process Memory`, sin separar por
  adaptador, así que hay duplicados): dwm, NVIDIA Overlay, Eden 772 MB, Wallpaper Engine 570 MB, explorer,
  Antigravity, Claude, HyperHDR, Steam. Wallpaper Engine y los programas con Chromium (Claude, Antigravity,
  Steam) son los candidatos claros para B.

## Lo que hay hoy en la app

Inventario por código del 6-dic (AES-1 lo confirma midiendo). La partida empieza en `launcher.rs` `start_at`
(evento `game-started`) y acaba en `watch` (`game-exited`). La app corre como usuario normal
(`visor-capturas.exe`, sin administrador) y **no ajusta prioridades, EcoQoS ni memoria en ningún sitio**.

Lo más caro, por orden de sospecha:

- **La ventana principal sigue viva detrás del juego, a pantalla completa** (`launcher.rs:143`, decisión
  antigua para volver rápido). Su WebView2 sigue pintando: un `requestAnimationFrame` permanente que sondea el
  mando en cada fotograma (`controller.svelte.ts:3047`), animaciones CSS infinitas (fondo `.blob`, anillo de
  portada, velas de racha, brillo de estantería), varios `backdrop-filter` y temporizadores (reloj 20 s,
  `ResumePill` 15 s, conexiones 1,5 s y 500 ms). No escucha `game-started` para pararse. Falta medir si Chromium
  la frena por estar tapada.
- **El vigilante de la partida enumera todos los procesos del sistema cada 250 ms** con `sysinfo`
  (`launcher.rs:260`), y además comprueba la ventana activa cada segundo.
- **Mando sondeado dos veces:** `pad.rs` cada 12 ms (si hay combinaciones) y `pad_counter` cada 15 ms
  (`launcher.rs:205`), más el sondeo del frontend en cada fotograma.
- **Logros:** relee del disco los ficheros de logros del juego cada 2 s (`achievements.rs:726`).
- **Rendimiento:** CPU, GPU, VRAM y temperatura cada 2 s toda la partida (`perf.rs`), aunque el menú no esté abierto.
- **Otros mientras dura:** `display::follow_game` cada 500 ms los 3 primeros minutos, Magpie cada 700 ms,
  el servidor del lector de novelas (lectura cada 5 ms, solo en Novelas), Raw Input y el gancho de ratón global
  (bloqueados en `GetMessageW`, sin coste en reposo).
- **Trabajo de fondo que puede coincidir:** escaneo de la biblioteca al volver el foco (1 por minuto como mucho),
  huellas del catálogo, carátulas de SGDB y Nintendo, sincronización del cliente cada 60 s, álbum de Nintendo cada
  hora, copia automática al arrancar.
- **Menú sobre el juego:** su ventana se crea oculta al empezar la partida y se reutiliza; su reloj de 1 s y el de
  `TileTime` siguen corriendo con la ventana oculta. Los avisos de logros, `peek` y el indicador de grabación se
  crean al vuelo.

## Parte A: la app en silencio

### Medir antes de tocar

- **Herramienta de medida reproducible** (`scripts/medir-partida.ps1`, fuera de la app): cada 2 s apunta CPU,
  memoria privada y VRAM dedicada **de todo el árbol de procesos de la app** (el ejecutable y sus
  `msedgewebview2` hijos, por PID padre), filtrando la VRAM por el LUID de la RTX 3070; escribe un CSV y un
  resumen (media, p95, máximo).
- **Fluidez del juego:** tiempos de fotograma con PresentMon 2.6.1 (versión de consola, firmada por Intel,
  descargada el 6-dic con permiso en `%LOCALAPPDATA%\Programs\PresentMon\`). Funciona sin administrador para
  procesos del usuario. Métrica: FPS medio, 1 % y 0,1 % bajos, fotograma p99 y tirones de más de 50 ms.
- **Uso** (hecho en AES-2, el 6-dic), con el juego abierto y en el punto de prueba:
  `.\scripts\medir-partida.ps1 -Juego eden.exe -Escenario hoy` (5 min por defecto, `-Segundos` para cambiarlo);
  después `.\scripts\medir-partida.ps1 -Comparar` pone todas las tandas en fila. Cada tanda queda en
  `%LOCALAPPDATA%\VisorMedidas\<fecha>-<juego>-<escenario>\` (muestras, fotogramas y resumen).
  En la prueba con Eden quedaban 2,6 GB de RAM libre: Eden solo usa 8,3 GB de memoria privada.
- **Escenarios**, cada uno 5 min con el mismo juego y el mismo punto: (1) app cerrada, (2) app como hoy,
  (3) app con los cambios. Tres juegos: uno pesado de PC (VRAM), Eden (CPU) y una novela visual (lo habitual).
- **Meta:** la app ≤ 0,5 % de CPU media, sin VRAM dedicada propia mientras la ventana está oculta, y los 1 % bajos
  del juego iguales que con la app cerrada (dentro del ruido entre tandas).

### Qué se cambia

1. **Una sola puerta «hay partida»** en Rust (`game_active()`) que consultan todos los módulos, y un evento al
   frontend al empezar y al terminar.
2. **Trabajo pesado aplazado:** miniaturas, escaneos de biblioteca, descargas (Nintendo, SGDB, rarezas),
   copias de seguridad e importaciones esperan en cola a que acabe la partida. La biblioteca está en un disco
   duro lento: cualquier lectura masiva durante la partida compite con el juego.
3. **Ventanas web dormidas:** al empezar la partida la ventana principal se oculta y su WebView2 se suspende
   (`ICoreWebView2_3::TrySuspend` con el controlador invisible: pausa scripts, temporizadores y animaciones y deja
   que Windows reutilice su memoria); al volver, `Resume`. Las ventanas auxiliares (menú sobre el juego, avisos de
   logros) se crean al vuelo o se suspenden igual mientras no se ven. Si la medición muestra que el proceso GPU de
   WebView2 sigue reteniendo VRAM, se pasa a la alternativa: destruir la ventana y recrearla al volver
   (decisión abajo).
4. **Prioridad baja para la app,** salvo lo que debe responder al instante: proceso en `BELOW_NORMAL` con EcoQoS
   (`PROCESS_POWER_THROTTLING_EXECUTION_SPEED`) y prioridad de memoria y disco baja; los hijos `msedgewebview2`,
   igual. **Excepción:** el hilo del atajo y del mando va por encima de lo normal y su memoria no se recorta:
   si un gancho de teclado de bajo nivel tarda más que `LowLevelHooksTimeout`, Windows lo quita sin avisar y el
   menú sobre el juego dejaría de abrirse. Por eso tampoco se usa `EmptyWorkingSet` sobre la propia app.
5. **Sondeos al mínimo:** el vigilante mira solo los PID del juego (y una enumeración completa cada pocos
   segundos para hijos nuevos) en vez de todos los procesos cada 250 ms; un solo sondeo de mando en Rust, al ritmo
   justo para el atajo; logros solo cuando cambia la fecha del fichero; rendimiento solo con el menú abierto o
   más espaciado; y fuera vigilantes que no hagan falta en partida.
6. **Frontend quieto:** al recibir «partida» se paran intervalos, animaciones infinitas y vídeos de fondo, por si
   la suspensión no llega a hacerse (Windows no la garantiza).

### Hecho el 6-dic, sin medir (commit c4695a3, AES-4 a AES-8)

- `src-tauri/src/quiet.rs`: `in_game()`; con el juego delante 4 s la WebView2 de la ventana principal se oculta y se
  suspende (la ventana nativa sigue en su sitio); despierta al tomar el foco (alt-tab, «Ir al visor») o al acabar la
  partida, y se vuelve a pedir la suspensión cada 60 s por si un evento la despertó. Proceso en `BELOW_NORMAL` durante
  la partida y `NORMAL` con el menú abierto; hilos del mando, del ratón y bucle principal en `THREAD_PRIORITY_HIGHEST`.
- Vigilante: solo los PID conocidos cada 250 ms (`OpenProcess`); enumeración completa cada 2 s, al morir uno o al
  pedir el cierre. Logros: lista de ficheros cada 10 s y lectura solo si cambian fecha o tamaño.
- Aplazados en partida: huellas del catálogo (se cortan), copia automática, álbum de Nintendo automático (reintenta
  en 5 min) y el reescaneo de la biblioteca al volver al visor.
- Interfaz: `html.quieto` pausa las animaciones con partida y sin foco; el sondeo del mando baja a 4 Hz sin foco.
- No se ha tocado: el doble sondeo de XInput (12 y 15 ms; XInput con mandos conectados es barato) ni `perf.rs`.
  Si la medición los señala, van después.

**Falta probarlo con un juego** (AES-3 y AES-9): que la ventana vuelva bien al hacer alt-tab, al cerrar el juego, con
el visor en la bandeja y con streaming, que el menú sobre el juego se abra igual de rápido, y medir cuánto libera.
Para comparar, «hoy» es la versión instalada (anterior a c4695a3) y «cambios» la compilada después. Si algo falla,
la ventana dormida se desactiva quitando la llamada a `quiet::tick` en `launcher.rs`.

## Parte B: modo partida

Investigación previa (6-dic, sin jugar): `docs/referencia/estudio-modo-partida.md`. Lo que más se nota es
liberar memoria (parar o cerrar a quien la ocupa), no la prioridad. Wallpaper Engine va primero: su orden
`-control stop` suelta 0,6 GB de RAM y 0,6 GB de VRAM sin riesgo. En este PC, el emulador de Android ocupa 4,5 GB
y es candidato a «cerrar».

### Lo que se hará (en orden de riesgo)

0. **Wallpaper Engine:** `wallpaper64.exe -control stop` al empezar y `-control play` al acabar, solo si estaba en
   marcha. Va antes que el resto porque es lo que más gana con menos riesgo. **Hecho el 6-dic (MP-11,
   `src-tauri/src/partida.rs`):** se apunta en `partida-restaurar.txt` antes de detenerlo y se deshace al arrancar
   si la app se cerró a media partida. Medido a mano: 543 → 22 MB de RAM y 600 MB menos de VRAM en la tarjeta;
   cada orden tarda ~1 s. Falta: probarlo dentro de una partida y un interruptor en Ajustes (fase «Ajustes»).
1. **Dar prioridad al juego:** clase de prioridad `ABOVE_NORMAL` (no `HIGH`, y nunca tiempo real) y sin EcoQoS.
   La prioridad de GPU alta (`D3DKMTSetProcessSchedulingPriorityClass`) solo como experimento medido: la
   programación de GPU por hardware está activada y no hay datos publicados.
2. **Apartar lo que estorba, por niveles** y siempre reversible:
   - **Bajar:** prioridad baja y EcoQoS a los procesos de fondo de una lista (navegadores, lanzadores, sincronización).
   - **Pausar:** suspender procesos de una lista de programas probados (chats sin llamada, navegadores sin
     audio) y reanudarlos al terminar. Nunca nada con voz, audio o streaming.
   - **Cerrar:** solo los que la persona marque, con cierre amable (`WM_CLOSE`, nunca matar), y volver a abrirlos
     al terminar si estaban abiertos.
3. **RAM:** recortar la memoria de los procesos **pausados** (`EmptyWorkingSet`) para que el juego tenga sitio;
   a un programa que sigue activo no, porque la vuelve a pedir enseguida.
   Vaciar la lista «standby» de Windows necesita administrador y su beneficio es discutido: solo si la medición lo
   justifica.
4. **VRAM:** no se puede quitar VRAM a otro proceso; se libera cerrando o pausando a quien la usa (Wallpaper Engine,
   programas con Chromium y aceleración por hardware) y con la propia app dormida. Investigar si Windows desaloja
   la VRAM de un proceso suspendido cuando el juego la pide.
5. **Windows:** proponer activar el Modo Juego (hoy está apagado; es un ajuste del sistema, lo decide la persona) y
   «No molestar» durante la partida si hay forma documentada.
6. **Restaurar siempre:** al terminar la partida todo vuelve a como estaba. El estado aplicado se guarda en disco
   antes de tocar nada, para deshacerlo al arrancar si la app o el PC se cerraron a media partida.

### Intocables

El juego y su lanzador (Steam, Eden…), Windows y sus servicios, el antivirus, el audio, **Sunshine/Apollo** (el
streaming a la tablet), **Magpie**, **HyperHDR**, los controladores de NVIDIA y la propia app. La lista va en el
núcleo y la persona no puede quitar nada de ella.

### Dónde va cada cosa

- `visor-core`: lógica pura con pruebas: clasificar procesos (intocable, bajar, pausar, cerrar), calcular el plan de
  acciones y el plan inverso para restaurar.
- `src-tauri/src`: un módulo nuevo que aplica y deshace en Windows y guarda el estado.
- Interfaz: una sección «Modo partida» en Ajustes (listas con lo que hay abierto ahora, nivel por programa,
  activar por juego) y una línea en el menú sobre el juego («3 programas en pausa, 1,2 GB libres»). Con maqueta.

## Decisiones

Tomadas:

- Primero A y luego B; B usa la medición de A.
- Nada se cierra sin que la persona lo haya marcado; por defecto solo «bajar» y «pausar».
- Todo se deshace al terminar la partida, también tras un cierre inesperado.

Abiertas (se preguntan cuando toque, con medidas delante):

- **Ventana principal en partida:** hoy se queda visible detrás del juego a propósito. Opciones: ocultarla y
  dormir su WebView2 (vuelta casi instantánea, puede retener algo de VRAM) o destruirla y recrearla (consumo casi
  nulo, la vuelta tarda 1–2 s). Recomendación: ocultar y dormir, y medir. Antes, averiguar por qué se dejó
  visible (foco al volver, juegos sin borde) para no romperlo.
- **Administrador:** solo con permisos de usuario (sin vaciar la lista standby ni tocar procesos elevados) o un
  ayudante elevado (tarea programada). Recomendación: sin administrador hasta que una medida demuestre que hace falta.
- **Modo partida por juego:** activo en todos por defecto con interruptor por juego, o al revés.
- **Descargar PresentMon** para medir la fluidez.
