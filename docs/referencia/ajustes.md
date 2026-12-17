# Referencia de ajustes del visor

Este documento recoge todos los ajustes de la aplicación, tanto los **Ajustes generales** como los **Ajustes del juego**, su estructura de división y las opciones disponibles en cada uno.

---

## 1. Ajustes generales

Los ajustes generales se dividen en **11 secciones** en el menú lateral (`SETTING_SECTIONS`). Dentro de cada sección, las filas se agrupan visualmente bajo **títulos de grupo**.

> **Visibilidad según dispositivo:**
> - **PC principal:** muestra las 11 secciones completas.
> - **PC cliente:** oculta las secciones *Modo partida*, *Frame Gen* y *Nintendo*; en *Conexiones* solo muestra el bloque *Otros PCs*; en *Biblioteca* oculta carpeta raíz, añadir juego y copias de seguridad.
> - **Tablet:** oculta *Motor de mandos*, *Modo partida*, *Frame Gen*, *Conexiones* y *Nintendo*; recorta opciones exclusivas de PC en *General*, *Mando*, *Biblioteca* y *Acerca de*.

---

### 1.1 General

#### Interfaz
- **Sonido de navegación** (`sound`): `Sí` / `No`. Pequeños sonidos al moverte por los menús y al confirmar.
- **Pantalla completa (F11)** (`fullscreen`, *solo PC*): `Sí` / `No`. Escala el lienzo de 1280×720 a toda la pantalla.
- **Monitor del visor** (`monitor`, *solo PC*): selector de monitor (`1 de N`, etc.). Lleva el visor a otro monitor; si no es el principal de Windows, lo pasa a principal mientras dura la partida (también para Magpie) y lo restaura al salir.
- **Abrir en el monitor del cursor** (`oncursor`): `Sí` / `No`. Al arrancar, abre el visor en el monitor donde está el cursor (si es `No`, usa el último monitor usado).

#### Audio
- **Salida de audio** (`audioout`): recorre los dispositivos de reproducción de Windows (`Altavoces`, `Auriculares`, etc.).
- **Cambiar audio con el mando** (`audiocombo`, *solo PC*): combinación de botones Xbox/XInput o `Desactivado` (permite aprender combinación con `A` o ciclar predefinidas con `‹ ›`).
- **Cambiar audio con el teclado** (`audiohotkey`, *solo PC*): atajo global de teclado o `Desactivado` (permite aprender tecla con `A` o ciclar predefinidas con `‹ ›`).

---

### 1.2 Apariencia

#### Aspecto
- **Tema** (`theme`): `Claro` / `Noche ahumada` (oscuro).

#### Pantallas
- **Vista de títulos** (`view`): `Cuadrícula` (paginada 5×2) / `Carrusel`.
- **Cuadrícula de capturas** (`shotsview`): `Continua` / `Agrupada por días`.
- **Orden de las capturas** (`shotsorder`): `Más recientes primero` / `Más antiguas primero`.
- **Estilo de las colecciones** (`collstyle`): `Aurora` / `Multicolor armonizada`.

#### Grafismos · SteamGridDB
- **Clave de API** (`sgdbkey`): introduce o pega la clave de `steamgriddb.com` (`Sin clave` / parcial oculta).
- **Descargar grafismos que falten** (`sgdbauto`): `Sí` / `No`. Al escanear, busca portada, hero y logo faltantes.
- **Buscar ahora los que falten** (`sgdbnow`): acción (`Buscar`). Revisa todos los juegos.
- **Cambiar grafismos de un juego…** (`sgdbgame`): acción (`Elegir juego`). Abre selector para cambiar portada, hero o logo desde SteamGridDB o desde archivo local.

---

### 1.3 Mando

#### Atajo de captura (*solo PC*)
- **Capturar con el mando** (`combo`): combinación Xbox/XInput o `Desactivado`.
- **Capturar con el ratón** (`mouse`): botón central o lateral del ratón, o `Desactivado`.
- **Capturar con el teclado** (`hotkey`): atajo global de teclado o `Desactivado`.

#### Menú sobre el juego (*solo PC*)
- **Abrir el menú con el teclado** (`qmkey`): atajo global de teclado o `Desactivado`.
- **Abrir el menú con el mando** (`qmpad`): combinación Xbox/XInput (sin compartir botones con captura ni audio) o `Desactivado`.
- **Abrir el menú con el ratón** (`qmmouse`): botón central o lateral (distinto al de captura) o `Desactivado`.
- **Mantener el atajo para forzar el cierre** (`qmhold`): `No` / `Sí · X s`. Mantener cualquiera de los 3 atajos fuerza el cierre del juego activo.
- **Pausar el juego con el menú abierto** (`qmpause`): `Sí` / `No`. Congela el proceso mientras el menú rápido está abierto.

#### Al capturar
- **Sonido al capturar** (`capsound`): `Sí` / `No`.
- **Miniatura al capturar** (`cappeek`): `Sí` / `No`. Muestra la captura 1,5 s en la esquina superior derecha.
- **Vibración al capturar** (`caprumble`): `Sí` / `No`. Pulso breve en el mando que hizo la captura.
- **Capturar solo en juegos** (`caponly`): `Sí` / `No`. Ignora capturas en el escritorio u otras apps.

#### Juegos escalados (Magpie)
- **Programa Magpie** (`magpieexe`, *solo PC*): muestra ruta detectada (`Auto · …`, ruta manual o `No encontrado`). `A` elige `Magpie.exe` a mano; `‹ ›` vuelve a detección automática.
- **Capturas de juegos escalados** (`magpie`): `Imagen escalada` / `Imagen original`.

---

### 1.4 Motor de mandos (*solo PC*)

#### Tus mandos
- **Panel de mandos y ranuras** (`nx_panel`): acción (`Abrir`). Muestra mandos conectados, batería real, cambio de perfil, vibración de prueba y ranuras virtuales.
- **Motor de mandos activo** (`nx_engine`): `Sí` / `No` (junto al número de mandos o `En espera`). Activa o detiene el motor Nexus.
- **Asistente de drivers** (`nx_wizard`): acción (`Abrir`). Comprueba e instala VIIPER, usbip-win2, HidHide y FakerInput.

#### Luz y sensaciones
- **Barra de luz** (`nx_lightbar`): acción (`Abrir`). Panel en vivo con 8 modos de luz, color, brillo, velocidad y destellos para DualSense/DS4.
- **Probar destello de evento** (`nx_lightbar_flash`): acción (`Probar`). Envía un pulso breve de prueba (`Captura / Logro`).
- **Sensaciones (Gatillos y Háptica)** (`nx_sensations`): acción (`Abrir`). Perfiles rápidos de 1 toque e intensidad háptica, más Modo avanzado (L2/R2, Audio Haptics USB/BT y vibración).
- **Editor de perfiles, curvas y macros** (`nx_editor`): acción (`Abrir`). Remapeo visual SVG, capas Shift, macros, curvas Bézier de sticks, Flick Stick, touchpad, giroscopio y vibración.
- **Ecosistema Nintendo (Switch 1 y Switch 2)** (`nx_nintendo`): acción (`Abrir`). Emparejamiento BLE Switch 2, unión/separación de Joy-Con 1/2, ratón óptico IR, fusión doble giroscopio, HD Rumble y calibraciones.
- **Cambio rápido con panel táctil (2 dedos)** (`nx_swipe_profiles`): `Sí` / `No`. Deslizar 2 dedos izquierda/derecha en DualSense cambia de perfil al vuelo.
- **Teclado en pantalla global (OSK)** (`nx_osk_global`): acción (`Abrir`). Teclado flotante en español para escribir con mando en juegos y Windows.

#### Modo y convivencia
- **Modo por defecto (Juegos PC)** (`nx_default_mode`): cicla entre `Inmersivo`, `Nativo directo` y `PlayStation / DSX` (usado por los juegos en modo `Automático`).
- **Puente directo con Visor (pad.rs)** (`nx_pad_bridge`): `Sí` / `No`. Lee el DualSense en modo compartido cuando no hay XInput para mantener navegación y combos.

#### Ocultación y Steam Input
- **Ocultar mandos físicos con HidHide** (`nx_hidhide`): `Sí` / `No` (indica estado `Lista blanca OK`, `Instalado` o `Sin instalar`).
- **Reclaim Steam Input automático** (`nx_reclaim_auto`): `Sí` / `No`. Intenta recuperar el mando si Steam lo atrapó antes que HidHide.
- **Recuperar mando de Steam ahora** (`nx_reclaim_now`): acción (`Ejecutar`). Fuerza la recuperación HID inmediata.

#### Red y diagnóstico
- **Servidores de red, emuladores y streaming** (`nx_network`): acción (`Abrir`). Configura DSU/Cemuhook UDP (`26760`), DSX UDP (`6969`), puente Sunshine/Moonlight y extras (OSC, OpenRGB, Game Bar, vJoy).
- **Diagnóstico, lecturas en vivo, XInput y copias** (`nx_diagnostics`): acción (`Abrir`). Lecturas en vivo, prueba de deriva/salud, test de feedback, comprobador XInput, backups, reset selectivo y ZIP de diagnóstico.

#### Mantenimiento
- **Reiniciar motor de mandos** (`nx_restart`): acción (`Reiniciar`). Reinicia limpiamente el sidecar `VisorNexusEngine`.
- **Comprobar ciclo de vida e IPC** (`nx_selftest`): acción (`Probar ahora`). Ejecuta 5 pruebas de vida, latencia IPC y HidHide.
- **Reparar broker VIIPER** (`nx_repair`): acción (`Reparar`). Verifica SHA-256 de `viiper.exe` y reinicia el broker en `127.0.0.1:32442`.
- **Registro de instalación (redactado)** (`nx_log`): acción (`Abrir`). Muestra `setup.log` ocultando claves de VIIPER.

---

### 1.5 Modo partida (*solo PC principal*)

#### Modo partida
- **Activar Modo partida** (`gmenabled`): `Sí` / `No`.
- **Detener Wallpaper Engine** (`gmwallpaper`): `Sí` / `No`. Pausa `wallpaper64.exe` al jugar y lo reanuda al salir.
- **Prioridad del juego** (`gmboost`): `Sí` / `No`. Sube el juego a `ABOVE_NORMAL` y desactiva EcoQoS.
- **Reabrir programas cerrados** (`gmrelaunch`): `Sí` / `No`. Reabre al terminar los programas marcados como `Cerrar`.

#### Windows
- **Modo Juego de Windows** (`gmwinmode`): muestra `Activado` / `Desactivado` / `Comprobar`; acción (`Abrir`) hacia Configuración de Windows.
- **Notificaciones y No molestar** (`gmwinquiet`): muestra `Silenciadas` / `Activas` / `Comprobar`; acción (`Abrir`) hacia Configuración de Windows.

#### Programas abiertos
- **Programas abiertos ahora** (`gmrefresh`): acción (`Actualizar`). Reescanea procesos abiertos (hasta 24 candidatos).
- **Filas dinámicas por aplicación abierta** (`gmapp:<key>`): por cada app detectada muestra consumo de RAM y cicla la acción al iniciar partida entre:
  - `Ignorar`
  - `Bajar` (prioridad baja + EcoQoS)
  - `Pausar` (suspender y liberar RAM)
  - `Cerrar` (cierre amable `WM_CLOSE`)

---

### 1.6 Frame Gen (*solo PC principal*)

#### Hardware y pantalla
- **GPU y VRAM** (`fg_gpu`): informativo. GPU DXGI principal, VRAM dedicada y soporte Dual GPU.
- **Monitor objetivo** (`fg_monitor`): informativo. Resolución, Hz, VRR, HDR y build de Windows.
- **Programación acelerada (HAGS)** (`fg_hags`): informativo (`Activado` / `Desactivado` / `Por defecto`).
- **Limitador y overlays** (`fg_limiter`): informativo. Backend de limitador (NVAPI DRS) y avisos de overlays conflictivos.

#### Lossless Scaling
- **Lossless Scaling** (`fg_lsexe`): muestra estado/atajo y ruta. `A` elige `LosslessScaling.exe` a mano; `‹ ›` vuelve a detección automática.
- **Tarea elevada de Lossless Scaling** (`fg_lstask`): acción (`Crear tarea`). Crea tarea programada para evitar avisos UAC si Lossless corre como administrador.
- **Restaurar Settings.xml de Lossless** (`fg_lsrestore`): acción (`Restaurar`). Restaura el respaldo previo de `Settings.xml`.

#### OptiScaler
- **Paquete OptiScaler** (`fg_optipkg`): acción (`Descargar` o `Actualizar` si ya hay versión en caché). Descarga la última release oficial con verificación SHA-256.
- **Paquete OptiPatcher (.asi)** (`fg_optipatcher`): acción (`Descargar` / `Actualizar`). Complemento opcional para GPUs AMD/Intel.
- **Caché de compatibilidad OptiScaler** (`fg_opticompat`): acción (`Sincronizar`). Reglas por título de DLL, modo FG y HUDfix.
- **Limpiar caché de paquetes OptiScaler** (`fg_optiremove`): acción destructiva (`Limpiar`). Borra descargas locales de la caché (sin tocar juegos ya instalados).

#### Diagnóstico
- **Actualizar diagnóstico de Frame Generation** (`fg_refresh`): acción (`Actualizar`). Reinspecciona hardware, pre-flight y paquetes.

---

### 1.7 Conexiones (*solo PC*)

#### Este PC (*solo PC principal*)
- **Nombre de este PC** (`connname`): abre teclado para editar el nombre visible en red.
- **Permitir conexiones** (`connon`): `Sí` / `No`. Activa el servidor local para tablets y otros PCs.

#### Dispositivos (*solo PC principal*)
- **Dispositivos** (`conndev`): cicla entre los dispositivos emparejados (`Ninguno` si no hay).
- **Renombrar dispositivo** (`connrename`): acción (`Renombrar`). Cambia el nombre del dispositivo seleccionado.
- **Quitar dispositivo** (`connrevoke`): acción destructiva con doble pulsación (`Quitar` → `Pulsa otra vez`).
- **Añadir dispositivo** (`connadd`): acción (`Añadir`). Abre el asistente de emparejamiento (PIN de 4 cifras o QR).

#### Avanzado (*solo PC principal*)
- **Puerto** (`connport`): edita el puerto TCP (`1024-65535`).
- **Direcciones detectadas** (`connaddrs`): informativo. IPs/direcciones detectadas automáticamente.
- **App «Juego actual» de Apollo** (`connapp`): acción (`Crear` / `Actualizar` / `Creada` / `Apollo no encontrado`).
- **Credenciales de Apollo** (`conncreds`): guarda usuario y contraseña del panel web de Apollo para emparejar Moonlight automáticamente.
- **Olvidar credenciales de Apollo** (`conncredsclear`): acción destructiva con doble pulsación (`Olvidar`).
- **Ocultar el cursor en el streaming** (`conncursor`): `Sí` / `No`.

#### Otros PCs
- *En PC principal:*
  - **Usar la biblioteca de otro PC** (`pcuse`): abre el asistente para vincular este equipo como PC cliente de otro PC.
- *En PC cliente:*
  - **Conectado a** (`pcmode`): muestra host y vía (`LAN` / `Tailscale` / `Sin conexión`); acción (`Reconectar`).
  - **Direcciones del PC principal** (`pcaddr`): acción (`Añadir`) para agregar IP o dominio `.ts.net` manual.
  - **Emparejar streaming (Moonlight)** (`pcstream`): acción (`Emparejar`).
  - **Moonlight** (`pcmoon`): `A` elige `Moonlight.exe`; `‹ ›` vuelve a detección automática.
  - **Sincronizar partidas locales** (`pcsync`): acción (`Sincronizar`). Envía horas, lectura y frases al PC principal.
  - **Encender el PC principal** (`pcwake`): acción (`Encender`) mediante Wake-on-LAN.
  - **Desconectar** (`pcunpair`): acción destructiva con doble pulsación (`Desconectar`).

---

### 1.8 Biblioteca

#### Carpeta (*solo PC principal*)
- **Carpeta de la biblioteca** (`root`): muestra ruta actual; `A` permite mover la biblioteca entera a otra carpeta o disco.
- **Volver a escanear la biblioteca** (`rescan`): acción (`Escanear`).

#### Juegos
- **Añadir juego…** (`addgame`, *solo PC principal*): acción (`Añadir`). Permite añadir ejecutable, emulador + ROM, carpeta de juegos o carpeta de capturas.
- **Juegos ocultos** (`hidden`): muestra cantidad y abre lista para restaurarlos.
- **Mostrar ocultos (atenuados)** (`showhidden`): `Sí` / `No`.

#### Partidas
- **Copiar partidas al cerrar el juego** (`savesauto`): `Sí` / `No`. Guarda copias `.zip` automáticas (conserva las 10 últimas por juego).
- **Base de partidas de Ludusavi** (`ludusavi`): descarga o actualiza la base de rutas de guardado (~18 MB).

#### Estadísticas
- **Contar ratón en las estadísticas** (`inputmouse`): `Sí` / `No`. Registra clics, rueda y distancia en partidas lanzadas desde el visor.
- **Contar teclado en las estadísticas** (`inputkeys`): `Sí` / `No`. Cuenta pulsaciones totales (sin registrar qué teclas).

#### Copia de seguridad (*solo PC principal*)
- **Crear copia de seguridad…** (`backup`): acción (`Crear copia`). Exporta `.zip` con base de datos y configuración.
- **Incluir medios del glosario** (`backupmedia`): `Sí` / `No`.
- **Restaurar copia de seguridad…** (`restore`): acción destructiva con doble pulsación (`Restaurar`).
- **Copia automática** (`autobackup`): `Sí` / `No`. Respaldo de `visor.db` cada 7 días (conserva 5).

#### Metas diarias
Las 4 metas ciclan entre `10`, `15`, `20`, `30`, `45`, `60`, `90`, `120`, `180` minutos al día (las de PC y Switch además permiten `Desactivada`):
- **Meta diaria · novelas visuales** (`goalvn`)
- **Meta diaria · novelas japonesas** (`goaljvn`)
- **Meta diaria · juegos de PC** (`goalpc`)
- **Meta diaria · Switch** (`goalswitch`)

#### Traducción · DeepSeek
- **Clave de DeepSeek** (`dskey`): introduce o pega la clave API de `platform.deepseek.com`.
- **Modelo de DeepSeek** (`dsmodel`): cicla entre `deepseek-chat` y `deepseek-reasoner`, o `A` para escribir otro nombre.

#### Anki (*solo PC*)
- **Anki · dirección de AnkiConnect** (`ankiurl`): URL (por defecto `http://127.0.0.1:8765`).
- **Anki · probar conexión** (`ankitest`): acción (`Probar`).
- **Anki · abrir al jugar** (`ankiauto`): `Sí` / `No`. Abre Anki minimizado al lanzar novelas japonesas.
- **Anki · programa** (`ankiexe`): ruta de `anki.exe` o `Buscar solo`.
- **Anki · mazo** (`ankideck`): cicla mazos de Anki o permite escribir uno.
- **Anki · crear mazo** (`ankicreate`): acción (`Crear`). Crea el mazo y el tipo de nota propio.
- **Anki · tipo de nota** (`ankimodel`): cicla entre `Visor · Japonés (propio)` y tus tipos de nota de Anki.
- **Anki · diseño de tarjeta** (`ankistyle`): `Limpio`, `Escena de juego`, `Cuaderno`, `Contexto primero` (`A` lo aplica en Anki).

#### Campos de la nota de Anki (*solo PC*)
Si usas un tipo de nota ajeno al propio, permiten asignar el campo destino de Anki (o `No se envía`):
- **Campo · palabra** (`map_word`)
- **Campo · lectura** (`map_reading`)
- **Campo · acepciones** (`map_meaning`)
- **Campo · frase** (`map_sentence`)
- **Campo · traducción** (`map_translation`)
- **Campo · captura** (`map_shot`)
- **Campo · audio** (`map_audio`)

#### Lectura
- **Grabar audio del juego** (`rechotkey`, *solo PC*): atajo global (`F9`, `F8`, `F7`, `Ctrl+F9`, `Alt+F9`, `Desactivado` o personalizado).
- **Frases guardadas · repasar** (`phrasesreview`): acción (`Repasar`). Abre el glosario global con repaso SRS.

---

### 1.9 Mi lista

#### Juegos parados
- **Avisar de juegos parados** (`liststalled`): `Sí` / `No`.
- **Días sin jugar** (`liststalleddays`): de `7` a `180` días (`‹ ›` cambia de 1 en 1; `A` suma 7 días).
- **Qué hacer con ellos** (`liststalledact`): `Preguntar` / `Pasar a Pendiente` / `Pasar a Abandonado`.

#### Jugando
- **Pasar solo a Jugando** (`listautoplay`): `Sí` / `No`. Pasa automáticamente de `Pendiente` a `Jugando` al lanzar un juego (o al detectarse en Switch).

---

### 1.10 Nintendo (*solo PC principal*)

#### Tiempo de juego
- **Cuenta de Nintendo** (`ntaccount`): conecta o desconecta la cuenta de Nintendo (solo lectura del historial).
- **Mínimo para importar un juego** (`ntmin`): umbral de minutos (o `Todos`).
- **Importar juegos ahora** (`ntimport`): acción (`Importar`). Crea fichas nuevas solo en la categoría `Switch`.

#### Álbum de capturas
- **Álbum de la Switch 2** (`ntalbum`): acepta aviso inicial y conecta/desconecta la sesión de Switch 2.
- **Clave de nxapi** (`ntalbumkey`): guarda el `shared secret` de `screenshotU` en el Administrador de credenciales de Windows.
- **Traer las capturas solas** (`ntalbumauto`): `Sí` / `No`. Sincronización diaria automática.
- **Traer ahora** (`ntalbumnow`): acción (`Traer`). Descarga capturas nuevas (omite vídeos).

---

### 1.11 Acerca de

#### Aplicación (*solo PC*)
- **Actualizaciones** (`update`): informativo o acción (`Buscar ahora` / `Instalar` / `Reintentar`).
- **Al cerrar, seguir en la bandeja** (`bgtray`): `Sí` / `No`.
- **Iniciar con Windows** (`bgstart`): `Sí` / `No`.
- **Minimizar** (`minimize`): acción (`Minimizar`).
- **Salir de la aplicación** (`quit`): acción destructiva (`Salir`).

#### PC conectado (*solo tablet*)
- **PC conectado** (`tabpc`): informativo (nombre y dirección del PC).
- **Estado** (`tabstate`): informativo (`Conectado` / `Sin conexión` y cambios pendientes).
- **Desconectar** (`tabdisc`): acción destructiva (`Desconectar`).

---

## 2. Ajustes del juego

Los ajustes individuales de cada juego se abren desde su ficha (`Start`, `Y`, clic derecho o botón Ajustes) y se dividen en **4 pestañas** (`GAME_TABS`). Solo aparecen las pestañas que tienen alguna fila aplicable a ese título.

---

### 2.1 Pestaña «Ficha» (`fic`)

Visible para fichas individuales (en colecciones/sagas solo salen imágenes y color):

- **Estado en Mi lista** (`status`): selector rápido entre:
  - `Sin estado`
  - `Pendiente`
  - `Jugando`
  - `Terminado`
  - `Abandonado`
- **Colecciones…** (`addcoll`): añade o quita el juego de las colecciones dentro de su misma categoría.
- **Fecha de lanzamiento…** (`release`): año y mes del título para orden cronológico.
- **Imágenes del juego…** (`sgdb`): descarga o cambia portada, fondo (hero), logo e icono desde SteamGridDB o archivos locales.
- **Color del juego…** (`accent`): `Automático` / `Manual` (tiñe la ficha, paneles y estadísticas).

---

### 2.2 Pestaña «Jugar» (`jug`)

Opciones de ejecución y rendimiento según plataforma y equipo:

- **Cerrar juego** (`closegame`, *si está en ejecución*): pide confirmación doble para cerrar o forzar el cierre del proceso.
- **Frame Generation** (`framegen`, *juegos lanzables en PC principal, excluyente con Magpie*):
  Cicla el motor con `‹ ›` o abre su **subvista completa** con `A`:
  - **Motor Frame Generation** (`engine`): `Desactivado`, `Automático`, `OptiScaler`, `Lossless Scaling` (*OptiScaler se bloquea en emuladores, juegos con Anti-Cheat o marcados como online*).
  - **Modo** (`mode`, *cuando no está desactivado*):
    - `Frame Gen 2×`
    - `Rescate 4K`
    - `Adaptive FG`
    - `Desbloqueo 30/60`
  - **Performance Mode** (`perf`, *cuando usa Lossless Scaling*): `Automático`, `Activado`, `Desactivado`.
  - **FPS Cap** (`fpscap`, *cuando no está desactivado*): `Automático`, `Sin límite`, o presets manuales (`30`, `40`, `45`, `50`, `58`, `60`, `70`, `80`, `90`, `116`, `120`, `140`, `160` FPS).
  - **Instalar OptiScaler** (`opti_install`) / **Reparar OptiScaler** (`opti_repair`) / **Desinstalar OptiScaler** (`opti_uninstall`): acciones 1-clic con respaldo de DLL original.
  - **Cambiar a Lossless Scaling** (`switch_ls`, *cuando usa OptiScaler*): cambia al motor universal en 1 clic.
  - **Avanzado** (`adv_toggle`, *colapsado por defecto*):
    - **Flow Scale (LSFG 3.1)** (`adv_flow`): `Automático`, `25 %`, `50 %`, `75 %`, `100 %`.
    - **API de captura (LS)** (`adv_capture`): `Automático`, `DXGI`, `WGC`.
    - **Queue Target (LS)** (`adv_queue`): `Automático`, `0`, `1`, `2`.
    - **Retardo de disparo (LS)** (`adv_delay`): segundos de estabilización antes de activar Lossless.
    - **Multiplicador Desbloqueo** (`adv_unlock_mult`): `2×` / `3×` (para modo *Desbloqueo 30/60*).
    - **Contador FPS de Lossless** (`adv_draw_fps`): `Sí` / `No`.
    - **Dual GPU (LSFG)** (`adv_dual_gpu`, *si hay más de una GPU DXGI*): `Desactivado` o selección de GPU secundaria.
    - **Forzar ventana sin bordes** (`adv_borderless`): `Sí` / `No` (*bloqueado si hay Anti-Cheat u online*).
    - **DLL de OptiScaler** (`adv_opti_dll`, *no en emuladores*): `Automático`, `dxgi.dll`, `winmm.dll`, `version.dll`.
    - **Motor OptiScaler FG** (`adv_opti_fg`, *no en emuladores*): `Automático`, `OptiFG`, `Nukem (DLSS-G)`, `Sin FG (solo upscaler)`.
    - **HUDfix (OptiScaler)** (`adv_opti_hudfix`, *no en emuladores*): `Automático`, `Activado`, `Desactivado`.
    - **OptiPatcher (.asi)** (`adv_opti_patcher`, *no en emuladores*): `Sí` / `No`.
    - **DisableFlipMetering** (`adv_opti_flip`, *no en emuladores*): `Sí` / `No`.
    - **Juego online / competitivo** (`adv_online`, *no en emuladores*): `Sí` / `No`.
    - **Monitor de salud (F1–F7)** (`adv_health`): `Sí` / `No`.
- **Mando (DualSense)** (`padmode`, *juegos lanzables en PC principal*):
  Cicla el modo con `‹ ›` o abre su **subvista con diagrama de ruta viva**:
  - **Modo de mando** (`mode`):
    - `Automático`
    - `Nativo directo`
    - `Inmersivo` (emulación Xbox 360 + Motor Nexus)
    - `PlayStation / DSX` (DualSense virtual + DSX UDP 6969 / DSU 26760)
    - `Ratón / Lectura` (cursor, clics y scroll, sin háptica ni gatillos)
  - **Detector DualSense (3 capas)** (`detect_ds`): analiza DLLs locales y PCGamingWiki para recomendar modo.
  - **En Bluetooth (modo nativo)** (`bt_policy`, *visible en modo Nativo directo*): `Solo nativo BT` / `Audio Haptics BT`.
  - **Instalar HidHide en Estación DualSense** (`open_wizard`, *visible si falta HidHide*).
- **Escalado con Magpie** (`magpie`, *juegos lanzables añadidos manualmente*):
  Cicla o abre lista con `Desactivado`, `Automático`, `Forzar 2x`, `Forzar 4x`.
- **Ejecutable…** (`setexe`, *juegos manuales en PC principal*): cambia el `.exe` que se lanza.
- **Carpeta de trabajo…** (`setdir`, *juegos manuales en PC principal*): cambia el directorio base de lanzamiento.
- **Opciones de PC cliente** (*solo cuando este equipo es cliente de otro PC*):
  - **Descargar a este equipo…** / **Ver progreso de descarga…** (`copyhere`).
  - **Jugar en streaming** (`streamplay`, *si está instalado también en local*): lanza vía Apollo + Moonlight.
  - **Traer partida del PC principal** (`syncpull`, *si está instalado en local*).
  - **Subir partida al PC principal** (`syncpush`, *si está instalado en local*).

---

### 2.3 Pestaña «Datos» (`dat`)

- **Abrir carpeta de capturas** (`folder`, *solo PC principal*): abre el directorio del juego en el explorador.
- **Añadir capturas…** (`addshots`, *solo PC principal*): importa imágenes sueltas a la galería del juego.
- **Partidas guardadas…** (`saves`, *fichas individuales con juego asociado*): consulta, crea copias manuales o restaura respaldos de Ludusavi.
- **Frases y repaso…** (`phrases`, *solo novelas visuales / novelas japonesas*): abre el glosario de frases guardadas de ese juego.
- **Volver a cargar las imágenes** (`reload`): recarga portada, hero y logo desde el disco.

---

### 2.4 Pestaña «Gestión» (`ges`)

- **Mover a otra categoría…** (`category`, *si es movible y hay más de una categoría*): abre lista de categorías destino conservando partidas, capturas y estado.
- **Ocultar de la biblioteca** (`hide`) / **Volver a mostrar en la biblioteca** (`unhide`): oculta o muestra el juego sin borrar archivos.
- **Quitar de la biblioteca** (`remove`, *si es eliminable*): requiere confirmación doble; retira la ficha manteniendo las capturas del disco.
