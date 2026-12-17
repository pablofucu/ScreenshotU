# Motor de mandos DualSense y DS4Windows Nexus (Sidecar C# + UI Svelte)

Plan maestro cerrado tras la auditoría del código fuente de **DS4Windows Nexus v1.0.2** (`DS4Windows-Nexus-Source.zip`, SHA-256 `e4381622a56866966af1eb94be42771bbba45fb7e0371d716159577684942e1b`) y la definición de producto con Pablo.

> **Enfoque:** **DualSense y DualSense Edge primero** (exprimir al máximo háptica nativa e inmersiva, barra de luz sincronizada con la app, gatillos adaptativos fáciles, panel táctil, batería real y teclado global con mando), manteniendo compatibilidad completa con los 42+ mandos físicos del motor (DS4, DS3, terceros, Switch 1 y Switch 2).

---

## 1. Decisiones cerradas con Pablo

1. **Arquitectura sidecar C# (.NET 10, self-contained `win-x64`) + puente Rust + UI Svelte:**
   - El motor de Nexus v1.0.2 se compila como proceso independiente sin WPF (`VisorNexusEngine.exe`, `<UseWPF>false</UseWPF>`, **self-contained `win-x64`** sin requerir instalación previa de .NET 10, GC Workstation concurrente) comunicado por doble Named Pipe JSON-RPC + eventos push bajo demanda con `src-tauri/src/nexus.rs`.
   - Toda la interfaz vive en Svelte siguiendo `docs/guia-diseno.md` (1280×720, mando de salón primero, cristal Wii U, tokens `--ink`/`--f1`/`--v1`, iconos SVG sin emojis, Claro y Noche ahumada).
   - Se respeta la licencia `GPL-3.0-or-later` manteniendo el sidecar como proceso separado con su `LICENSE.txt`, avisos y fuente correspondiente.
2. **3 modos claros por juego (USB y Bluetooth sin engaños):**
   - **Nativo directo:** para juegos PC con soporte nativo DualSense (*Spider-Man, Returnal, Cyberpunk 2077, Ghost of Tsushima, Horizon…*). Al lanzar el juego, el motor **libera el DualSense físico** (no lo oculta con HidHide) para obtener **100 % de háptica HD nativa, gatillos reales del juego y altavoz nativo por USB**. Si se juega por **Bluetooth**, ofrece activar opcionalmente **Audio Haptics BT** para suplir la háptica HD que Windows no transporta por audio BT.
   - **Inmersivo (DualSense en cualquier juego):** emula salida **Xbox 360** (100 % compatible con juegos antiguos y modernos) mientras aplica localmente **Audio Haptics (USB y BT)**, **Trigger Lab**, **perfiles de luz** y **giroscopio**.
   - **PlayStation / Mods DSX:** salida virtual **DualSense / DualSense Edge / DS4** (iconos PlayStation + remapeos/gyro) + servidor **DSX UDP (6969)** para juegos con mods de gatillos adaptativos.
3. **Detector de compatibilidad DualSense nativo en 3 capas (funciona Día 1 en juegos recién salidos):**
   - **Capa 1 — Escáner local de binarios/DLLs (offline, Día 1):** busca en la carpeta del juego DLLs del SDK PlayStation PC (`libScePad.dll`, `ScePad.dll`, `DualSense*.dll`, `PlayStationPC*.dll`), referencias HID DualSense (`054C:0CE6` / `0DF2`), `SDL2`/`SDL3` HIDAPI PS5 o mods DSX instalados.
   - **Capa 2 — Consulta online cacheada:** PCGamingWiki (`DualSense controllers`, `Adaptive triggers`, `Haptic feedback`, `Light bar`, `Wireless`) + metadatos de Steam Store, guardados en BD local con refresco bajo demanda.
   - **Capa 3 — Aprendizaje en 1 clic:** si el usuario cambia el modo en `GameSettings` o `QuickMenu`, queda fijado permanentemente para ese título.
4. **Modos por defecto por categoría** (respetando la regla fija de no tocar ni mezclar categorías):
   - **Juegos (PC):** *Auto / DualSense* (Nativo directo si compatible; si no, Inmersivo con Audio Haptics en modo `Mix` 50–65 % y enfoque en graves 160–240 Hz).
   - **Switch / Emuladores:** *Mando + Giroscopio (DSU/Cemuhook UDP)* + Audio Haptics moderado.
   - **Novelas visuales y Novelas japonesas:** **Modo Ratón / Lectura** (stick izquierdo o touchpad = cursor suave, Cruz/R2 = clic izq., Círculo/L2 = clic der., L1/R1 = rueda de scroll, Triángulo/Cuadrado = Auto/Skip, **Audio Haptics y gatillos apagados**).
   - Cualquier título hereda el modo de su categoría salvo personalización explícita en `GameSettings`.
5. **Perfiles de color con efectos + sincronización viva con la app (`atmos.ts`):**
   - **En los menús de Visor:** Inicio/menús generales en efecto **Arcoíris** suave; dentro de una categoría adopta su color vivo (`--v1`); dentro de un juego adopta el **color de ese juego** (manual o portada).
   - **Destellos de eventos (0,5–1,5 s):** captura tomada (flash blanco/cian), logro desbloqueado (pulso según rareza: azul/verde/naranja/rojo/violeta/dorado platino), batería baja y carga.
   - **8 modos de perfil de color configurables (USB y Bluetooth, incluso con Audio Haptics activo):** *Automático (app/juego)*, *Sólido*, *Respiración*, *Arcoíris*, *Reactivo al audio/vibración*, *Por batería*, *Macro secuencial*, *Nativo del juego (`Passthru`)*.
6. **Cambio rápido de perfil con panel táctil y botón Mute:**
   - **Deslizamiento con 2 dedos izquierda / derecha** sobre el panel táctil del DualSense con lista blanca configurable de perfiles.
   - **Zonas táctiles / combos** (`PS + Touch Izq/Der/Sup` o `Multitouch`) mediante Acciones Especiales.
   - **Botón Mute del DualSense** opcional como conmutador entre dos perfiles usando el LED naranja como indicador visual.
   - Al cambiar: cambio de color LED + micro-pulso háptico + aviso discreto en esquina.
7. **Trigger Lab en 2 niveles (fácil desde el sofá):**
   - **Nivel 1 (Presets por género en 1 clic + prueba física de 6 s):** *Nativo del juego*, *Sin efecto*, *Automático (Rumble a gatillos)*, *Shooter · Precisión*, *Shooter · Automática*, *Conducción*, *Arco / Aventura* y *Competitivo (Hair Trigger)*.
   - **Nivel 2 (Personalizar opcional):** Enlazados (`L2 = R2`) o Independientes (`L2 ≠ R2`), modos *Resistencia (`Feedback`)*, *Clic de arma (`Weapon`)* o *Vibración (`Vibration`)*, 3 deslizadores (*Inicio*, *Tope/Ritmo*, *Fuerza*), *Full Pull* en 2 etapas y guardado de presets propios.
8. **Teclado en pantalla (OSK) global para escribir con el mando:**
   - Además del `Osk.svelte` interno de la app, ventana overlay flotante (`WS_EX_NOACTIVATE`, sin robar foco) invocable desde un combo del mando o `QuickMenu` que inyecta teclas reales en juegos y Windows vía `SendInput` / `FakerInput`.
9. **Lectura fiel de batería:**
   - Lectura directa del firmware por HID: DualSense/Edge en sus **9 escalones reales** (`BATTERY_MAX = 8`, pasos de ~12,5 %) + flags exactos de *Cargando* y *Carga completa*; DS4 en pasos de 10 %; Switch 2 en 3 bandas (*Bajo/Medio/Alto*). Mostrada con barras + % real + icono de carga en barra superior, Ajustes y `QuickMenu`.

---

## 2. Radiografía real del código fuente (Nexus v1.0.2)

- **Runtime:** `.NET 10` (`net10.0-windows10.0.19041.0`, x64), GC Workstation concurrente (`ServerGarbageCollection=false`).
- **Bus virtual:** **Alia5 VIIPER** (`127.0.0.1:32442` API autenticada/cifrada + `127.0.0.1:32441` USBIP) + **usbip-win2** (`v0.9.8.1`). Salidas virtuales activas: `Xbox 360`, `DualShock 4`, `DualSense` y `DualSense Edge` (Xbox One y Switch 2 virtual bloqueadas en Alia5 v1.0.2).
- **Entradas físicas (hasta 8 ranuras):** DualSense y DualSense Edge (USB/BT), DualShock 4 v1/v2 y ~30 mandos PS4 de terceros, DualShock 3 / SIXAXIS (DsHidMini/BthPS3), Switch Pro 1 y Joy-Con 1, Switch 2 Pro (`057E:2069` USB/BLE) y Joy-Con 2 L/R (`057E:2067`/`2066` BLE), y puente Sunshine/Moonlight.
- **Acoplamiento WPF auditado:** solo **~78 apariciones en 18 ficheros** dentro de `DS4Control` + `DS4Library` (principalmente `ViiperSetupManager.cs` 34 y `ControlService.cs` 16). Se sustituyen por un sink de eventos IPC y una cola de mensajes ligera sin WPF.
- **Dependencias del núcleo:** `NAudio`, `Concentus` (Opus), `BouncyCastle.Cryptography`, `rnnoise.dll`, `FakerInputWrapper`/`FakerInputDll`, `SharpOSC`, `SbcSharp` (SBC), `CsWin32`, `NLog`, `TaskScheduler`.

### Arquitectura de integración

```mermaid
flowchart LR
    HW["Mandos físicos\nDualSense · Edge · DS4\nDS3 · Switch 1 y 2 · Sunshine"] <--> CS["Sidecar C# (.NET 10)\nVisorNexusEngine.exe\n(sin WPF · GC Workstation)"]
    CS <--> VIIPER["Alia5 VIIPER + USBIP\n127.0.0.1:32441-32442\n(Xbox360 / DS4 / DS / Edge)"]
    CS <--> DRV["Drivers opcionales\nHidHide · FakerInput · vJoy"]
    CS <--> NET["Servidores locales\nDSU 26760 · DSX 6969\nOSC 9000 · OpenRGB"]
    CS <-->|"Named Pipe\nJSON-RPC + eventos bajo demanda"| RUST["Backend Rust (Tauri)\nsrc-tauri/src/nexus.rs\n+ visor-core (BD/escáner)"]
    RUST <--> APP["Integración Visor\npad.rs · launcher.rs · partida.rs\napollos/stream · quickmenu.rs · osk"]
    RUST <--> UI["UI Svelte (Cristal Wii U)\nEstudio de Mando · GameSettings\nQuickMenu · OSK Global · atmos.ts"]
```

- **Regla «Juego primero»:** 0 % de telemetría de alta frecuencia en partida; solo eventos discretos (conexión, batería, cambio de perfil). Los flujos a 30–60 Hz (lecturas en vivo, vúmetros Audio Haptics, prueba de salud) solo se suscriben mientras la vista está abierta.
- **Convivencia con `pad.rs`:** si el perfil activo emula salida PlayStation (no XInput) o libera el DualSense en modo Nativo, el sidecar reenvía el estado normalizado de navegación y los combos globales (`QuickMenu`, captura, audio, OSK global) a Rust para no perder nunca el control de la app.

---

## 3. Catálogo completo de funciones por grupos (`G0`–`G11`)

### Grupo 0 — Cimientos del Sidecar C#, IPC y Ciclo de vida
**Origen C#:** `App.xaml.cs`, `ControlService.cs`, `AppSettingsDTO.cs`, `ScpUtil.cs`, `ManagedAudioLatencyLease.cs`, `MultimediaThreadRegistration.cs`.
- `G0.1` Compilación headless (`VisorNexusEngine`, `.NET 10`, `<UseWPF>false</UseWPF>`) sustituyendo las ~78 referencias a WPF por cola de eventos y `ISetupProgressSink`.
- `G0.2` Servidor IPC Named Pipe (`\\.\pipe\visor-nexus-<pid>`) con JSON-RPC 2.0 y suscripciones push bajo demanda.
- `G0.3` Supervisión desde `src-tauri/src/nexus.rs`: Start/Stop/Restart, Job Object de Windows (cero huérfanos) y recuperación ante caída.
- `G0.4` Almacenamiento en datos de Visor con importación limpia de perfiles XML existentes de DS4Windows/Nexus.
- `G0.5` Prioridad del proceso (`Normal`/`AboveNormal`/`High`), MMCSS y `SustainedLowLatency` en audio activo.
- `G0.6` Puente con `pad.rs` para navegación y atajos globales con mandos no-XInput o en modo Nativo.
- `G0.7` `DisconnectBTAtStop` (apagar mandos BT al parar) y `QuickCharge` (desconectar BT al enchufar USB).
- **Maqueta elegida para ciclo de vida e IPC (`MDM-4`, P-36 opción 1):** [maquetas/motor-mandos/pulso-canal-vivo.html](../maquetas/motor-mandos/pulso-canal-vivo.html) («Pulso de canal vivo»: diagrama `Visor (Rust)` ⇄ doble Named Pipe ⇄ `Sidecar C#` en `SettingPreview`, suite segura de 5 hitos con tiempos en ms, filas *Reiniciar motor* y *Comprobar ciclo de vida e IPC* en *Mantenimiento*, franja discreta en `QuickMenu › TilePad` y autorecuperación silenciosa hasta 3 intentos con toast discreto).

### Grupo 1 — Drivers, Instalación guiada, HidHide y Modo Nativo directo
**Origen C#:** `Nexus.Viiper/*`, `Alia5ViiperBackend.cs`, `Alia5SetupResume.cs`, `ViiperSetupManager.cs`, `Viiper*Repair.cs`, `HidHide*.cs`, `OutputKBM/FakerInput*.cs`.
- `G1.1` Comprobación asíncrona de dependencias (VIIPER, `usbip-win2`, conflictos Citrix USB Monitor, HidHide, FakerInput, runtime .NET 10).
- `G1.2` Descarga verificada por SHA-256 e instalación/arranque de **Alia5 VIIPER**.
- `G1.3` Instalación guiada de **usbip-win2** con checkpoint atómico y reanudación automática tras reinicio de Windows.
- `G1.4` Reparación 1-clic del broker VIIPER y `setup.log` con claves redactadas.
- `G1.5` Instalación verificada y gestión automática de **HidHide** (ocultación física + lista blanca del motor).
- `G1.6` **Reclaim Steam Input** automático (ocultar + reiniciar colección HID sin cerrar Steam).
- `G1.7` **Modo Nativo directo por juego** (liberar temporalmente el DualSense físico de HidHide/emulación al lanzar juegos compatibles y retomarlo al cerrar).
- `G1.8` Instalación verificada de **FakerInput** (teclado/ratón kernel para juegos con anti-cheat y OSK global).
- **Maqueta elegida para el asistente (`MDM-2`, P-34 opción 1):** [maquetas/motor-mandos/estacion-dualsense.html](../maquetas/motor-mandos/estacion-dualsense.html) («Estación DualSense», híbrido de 3 niveles + panel derecho vivo, dentro de la nueva sección `Ajustes › Motor de mandos`, con reanudación automática tras reinicio de Windows solo si hay checkpoint pendiente).
- **Maqueta elegida para Modo nativo y convivencia (`MDM-3`, P-35 opción 1):** [maquetas/motor-mandos/ruta-viva-nativo.html](../maquetas/motor-mandos/ruta-viva-nativo.html) («Tarjeta de ruta viva»: patrón Frame Generation en `Ajustes del juego › Jugar › Mando`, grupo «Modo y convivencia» con vista previa de ruta en `Ajustes › Motor de mandos` y hoja de `QuickMenu` con modo activo y puente `pad.rs`).

### Grupo 2 — Panel de Mandos, Batería real, Ranuras virtuales y `QuickMenu`
**Origen C#:** `ControllerOverviewControl.xaml*`, `OutputSlotManagerControl.xaml*`, `ControllerRuntimeStatus.cs`, `OutputSlotManager.cs`, `DS4Devices.cs`, `DualSenseDevice.cs`.
- `G2.1` Detección hotplug de los 42+ mandos soportados (hasta 8 ranuras) con prioridad visual DualSense/Edge.
- `G2.2` Vista General: modelo, USB/BT, **batería real del firmware** (barras + % en escalones reales + *Cargando/Completa*), tasa de reporte (Hz/ms), perfil activo, salida virtual y carriles de feedback.
- `G2.3` Acciones rápidas por mando: cambiar perfil, vincular perfil a MAC (`LinkedProfiles`), desconectar BT, identificar/ping con vibración corta.
- `G2.4` Gestor de Ranuras de Salida (Output Slots): ver XInput asignado, reserva **Dinámica** vs **Permanente**, conectar/desconectar mandos virtuales y selector de salida (`Xbox 360` / `DualShock 4` / `DualSense` / `DualSense Edge`).
- `G2.5` Opciones por familia de hardware (`Device Options`): activar familias, modo copia DS4, barra LED y Mute LED DualSense, LED Home Switch.
- `G2.6` Evolución de `TilePad.svelte` en `QuickMenu` + indicador discreto de batería en la barra superior de Visor.

### Grupo 3 — Perfiles de Color con Efectos y Sincronización Viva con Visor
**Origen C#:** `DS4LightBar.cs`, `NexusLightbarReportComposer.cs`, `LightbarMacroCreator.xaml*` + **motor propio de efectos en sidecar** sincronizado con `src/lib/atmos.ts`.
- `G3.1` **Sincronización viva con la app:** Arcoíris en Inicio/menús, color vivo `--v1` de cada categoría, y color manual/portada del juego al navegar su ficha.
- `G3.2` **Destellos de micro-eventos:** flash al tomar captura, pulso por rareza al desbloquear logro (azul/verde/naranja/rojo/violeta/platino), aviso de batería baja y estado de carga.
- `G3.3` **8 modos de perfil de color configurables (global y por juego, USB y BT):** Automático (app/juego), Sólido, Respiración (*Breathing*), Arcoíris fluido, Reactivo al audio/vibración, Por batería, Macro secuencial y Nativo del juego (`Passthru`).
- `G3.4` Regla de composición garantizada en Bluetooth con Audio Haptics activo (vía `NexusLightbarReportComposer`).

### Grupo 4 — Perfiles por Categoría y por Juego, Detector DualSense 3 Capas y Cambio Táctil
**Origen C#:** `ProfileDTO.cs`, `AutoProfilesDTO.cs`, `PresetOption.cs`, `NexusImmersionPresets.cs`, `NexusProfileHistory.cs`, `NexusWorkspaceTools.cs`, `SwipeProfilesEditor.xaml*`, `ControlService.cs` (`TouchpadSlide`, `DualSenseMuteButtonRuntimePolicy`).
- `G4.1` CRUD completo de perfiles XML compatibles con Nexus (crear, duplicar, renombrar, borrar, importar/exportar) + presets base (*Gamepad*, *Gamepad+Gyro*, *Mixto*, *Ratón/Lectura*, *KBM*) y presets de inmersión.
- `G4.2` **Perfiles por defecto por categoría:** Auto/DualSense en Juegos PC, Mando+DSU en Switch/Emuladores y **Modo Ratón/Lectura** en Novelas visuales y Novelas japonesas.
- `G4.3` **Detector de compatibilidad DualSense nativo en 3 capas** (`visor-core`): escáner local de binarios/DLLs Día 1 + consulta cacheada PCGamingWiki/Steam + sobreescritura manual por juego.
- `G4.4` **Integración en `GameSettings.svelte` (pestaña `Jugar`) + `launcher.rs` / `partida.rs`:** elegir modo (*Nativo / Inmersivo / PlayStation-DSX*) y perfil por juego con aplicación automática al lanzar y restauración al cerrar (más Auto Profiles por `.exe` suelto como extra).
- `G4.5` **Cambio rápido de perfil con panel táctil y botón Mute:** deslizamiento 2 dedos izq/der con lista blanca de perfiles, zonas/combos (`PS + Touch`), conmutador opcional en botón Mute (con LED naranja chivato), aviso en esquina y micro-pulso háptico.
- `G4.6` Historial automático de versiones y comparador de perfiles (`NexusProfileHistory`, `NexusProfileReview`).

### Grupo 5 — Trigger Lab (Gatillos adaptativos en 2 niveles)
**Origen C#:** `TriggerLabControl.xaml*`, `TriggerLabEffectEncoder.cs`, `TriggerLabProfileEffectRestoration.cs`, `ProfileFeatureSettings.cs`, `TriggerEffects.cs`, `NexusEdgeTriggerStatus.cs`.
- `G5.1` **Nivel 1 — Presets por género en 1 clic:** *Nativo del juego*, *Sin efecto*, *Automático (Rumble a gatillos)*, *Shooter Precisión*, *Shooter Automática*, *Conducción*, *Arco / Aventura*, *Competitivo (Hair Trigger)*, con botón **Probar ahora (6 s)** en la mano.
- `G5.2` **Nivel 2 — Editor personalizado:** Enlazados (`L2 = R2`) o Independientes (`L2 ≠ R2`), modos `Feedback` / `Weapon` / `Vibration`, 3 deslizadores (*Inicio*, *Tope/Ritmo*, *Fuerza*), compatibilidad con los 18 efectos heredados y guardar/renombrar/borrar presets propios.
- `G5.3` **Full Pull (dos etapas)** con 6 modos y acción secundaria al fondo + **Game Rumble Vibration** por gatillo y fallback automático.
- `G5.4` Aviso de topes traseros físicos en DualSense Edge y conmutador rápido en `QuickMenu`.

### Grupo 6 — Audio Haptics y Audio del Mando (Altavoz, AUX, Micrófono, Mute)
**Origen C#:** `AudioHapticsControl.xaml*`, `AudioHapticsService.cs`, `ProcessLoopbackWaveCapture.cs`, `AutomaticGameAudioDetector.cs`, `DualSenseBluetoothAudioPacer.cs`, `DualSenseAudioPassthrough.cs`, `DualSenseBluetoothSpeakerPassthrough.cs`, `DualShock4*Audio*.cs`, `SbcSharp/*`, `DualSenseMicrophoneProcessor.cs`, `NvidiaAudioNoiseSuppressor.cs`.
- `G6.1` **Audio Haptics por USB y Bluetooth** (portadora Opus silenciosa en BT): captura de audio del sistema o **por proceso/PID exacto** alimentado desde `partida.rs` (con detector automático como respaldo y botón de recuperación «Usar audio del sistema»).
- `G6.2` Defaults inteligentes por categoría (activo en `Mix` 50–65 % / graves 160–240 Hz en Juegos y Emuladores; apagado en Novelas y en juegos DualSense nativos USB), ganancia 0–200 % + presets (*Suave / Medio / Fuerte*), fuerza L/R, balance, filtrado DSP avanzado (Bass Focus, Response, Ramp, Fade), medidores en vivo y prueba de 3 s.
- `G6.3` **Altavoz y auriculares AUX del mando (DualSense y DS4, USB y BT):** streaming de sistema o app seleccionada, modo *Solo auriculares*, volúmenes independientes, compresión y realce de graves.
- `G6.4` **Micrófono y políticas del botón Mute:** volumen, passthrough a Windows, supresión de ruido (*Off / Balanced / Strong RNNoise / NVIDIA AI*) y acciones del botón Mute (LED, silenciar micro/altavoz/ambos o alternar perfiles).
- `G6.5` Controles rápidos de Audio Haptics y altavoz en `QuickMenu`.

### Grupo 7 — Teclado en Pantalla (OSK) Global con Mando
**Origen propio + motor KBM de Nexus (`OutputKBM/SendInputHandler.cs`, `FakerInputHandler.cs`, `src/lib/osk.svelte.ts`):**
- `G7.1` Ventana overlay flotante `WS_EX_NOACTIVATE` (no roba foco al juego ni a Windows), estilo cristal Wii U, invocable desde combo del mando o `QuickMenu`.
- `G7.2` Navegación con D-Pad, sticks o touchpad (disposición española completa con acentos, símbolos, pegar portapapeles y teclas especiales como Intro/Tab/Esc/flechas).
- `G7.3` Inyección de teclas vía `SendInput` / `FakerInput` del sidecar para escribir en juegos, chats, navegadores y cuadros de texto de Windows sin teclado físico.

### Grupo 8 — Editor de Perfiles A: Mapa Visual, Remapeo, Shift, Macros y Acciones Especiales
**Origen C#:** `ProfileEditor.xaml*`, `BindingWindow.xaml*`, `RecordBox.xaml*`, `SpecialActionEditor.xaml*`, `Mapping.cs`, `MacroParser.cs`, `ActionsDTO.cs`.
- `G8.1` Mapa SVG interactivo por modelo (DualSense, Edge, DS4, Switch Pro, Joy-Con) + lista filtrable con entrada en vivo y detector de conflictos.
- `G8.2` Remapeo completo a mando virtual, teclado (Scan Code / Toggle), ratón/rueda, Sin asignar o Por defecto.
- `G8.3` **Shift Modifiers** (>40 disparadores, incluidos Fn/palancas Edge y sensores Switch 2) + extras por botón (rumble, color/macro LED, cambio de sensibilidad de ratón).
- `G8.4` **Grabador y Editor de Macros:** retardos reales o manuales, una vez o repetir al mantener, botones de ratón 4/5, pasos de rumble y luz, presets de macros.
- `G8.5` **Acciones Especiales:** Macro, Lanzar programa, Cargar perfil (con descarga), Pulsar tecla, Botón Multi-Acción (toque/mantener/doble toque), Comprobar batería, Desconectar BT, Calibrar volante/giroscopio.

### Grupo 9 — Editor de Perfiles B: Sticks, Curvas Bézier, Gatillos, Touchpad, Giroscopio y Vibración
**Origen C#:** `ProfileEditor.xaml*` (Axis Config, Touchpad, Gyro, Advanced), `BezierCurveEditor/*`, `DS4StickProfileTransform.cs`, `FlickStickCalibrationTurn.cs`, `FakeTrackball.cs`, `OneEuroFilter.cs`, `Debouncer.cs`.
- `G9.1` Sticks L/R: deadzone radial/axial, anti-deadzone, max zone/output (+ Force), escala vertical, rotación, fuzz, **Square Stick**, **Anti-Snapback**, **Outer Bind**, **Delta Acceleration**, **Flick Stick** calibrable.
- `G9.2` Curvas de respuesta (Linear, Precision, Quadratic, Cubic, Easeout) + **editor de Curvas Bézier nativo en Svelte SVG** (usable con mando y ratón).
- `G9.3` Gatillos L2/R2 (curvas, sensibilidad, Hip Fire, Two-Stage), Touchpad en sus 5 modos (*Mouse* con Trackball/tap/doble tap/scroll, *Controles* 4 zonas, *MouseJoystick*, *Absolute Mouse* por monitor EDID, *Passthru*).
- `G9.4` Giroscopio/Sixaxis en 6 modos (*Controles + Volante 360°*, *Mouse*, *MouseJoystick*, *Directional Swipe*, *Passthru*, suavizado **OneEuroFilter**, activación/pausa/toggle).
- `G9.5` Ajustes avanzados de perfil: boost/inversión/autostop de vibración, potencia háptica DualSense, `BTPollRate`, inactividad BT, **Debouncing (ms)** y `DinputOnly`.

### Grupo 10 — Ecosistema Nintendo (Switch 1 y Switch 2: Pro 2 y Joy-Con 2)
**Origen C#:** `SwitchProDevice.cs`, `JoyConDevice.cs`, `DS4Control/Switch2/*` (>100 ficheros), `Switch2StickCalibrationWindow.xaml*`.
- `G10.1` Switch Pro 1 y Joy-Con 1 (USB/BT, calibración de fábrica, HD Rumble, unión/separación de par, LED Home).
- `G10.2` Switch 2 Pro (USB/BLE) y Joy-Con 2 L/R (BLE): descubrimiento y asociación BLE dedicada, unión/separación y modo agarre vertical/horizontal.
- `G10.3` **Ratón óptico IR sobre escritorio** (sensibilidad L/R, detección de superficie, scroll con stick, capa Shift al apoyar).
- `G10.4` **Apuntado por inclinación Switch 2:** fusión doble giroscopio, estabilizador de horizonte, asistencia de magnetómetro, pausa con botón y amortiguación al pulsar botones o tocar escritorio.
- `G10.5` Segunda capa (`Mode Shift`), sticks como puntero/scroll/tap, HD Rumble con gatillos impulso Xbox, auriculares USB Pro 2, layout Nintendo/Xbox y calibraciones (sticks/giro/magnetómetro).

### Grupo 11 — Servidores de Red, Emuladores, Streaming y Diagnóstico Profesional
**Origen C#:** `UdpServer.cs`, `DSXUdpServer.cs`, `Sunshine/*`, `MoonlightVirtualDevicePolicy.cs`, `OscMonitoringWorker.cs`, `OpenRGBServer.cs`, `GameBarIntegration.cs`, `vJoyFeeder.cs`, `ControllerReadingsControl.xaml*`, `NexusHealthWindow.xaml*`, `NexusFeedbackSetupWindow.xaml*`, `NexusXInputWindow.xaml*`, `NexusMaintenanceWindow.cs`, `NexusLogFilter.cs`.
- `G11.1` **Servidor DSU / Cemuhook UDP (26760)** con suavizado OneEuro (destacado para emuladores Switch/Wii U/GameCube/3DS).
- `G11.2` **Servidor DSX UDP (6969)** para mods de gatillos adaptativos y luces en juegos PC.
- `G11.3` **Puente Sunshine / Moonlight** integrado con nuestro flujo de streaming Apollo/tablet/multi-PC.
- `G11.4` Integraciones opcionales (colapsadas en Avanzado): **OSC (9000)**, **OpenRGB**, **Xbox Game Bar** y **vJoy Feeder**.
- `G11.5` **Lecturas en vivo** (sticks entrada/salida, deadzone, deriva, Sixaxis, L2/R2, latencia) y **Salud del mando** (deriva en reposo, rango de botones, intervalo medio/pico de reportes, underruns de háptica).
- `G11.6` **Asistente de pruebas de Feedback** (rumble HID 3 s, Audio Haptics 3 s, Trigger Lab 6 s, luz), **Calibración de sticks** y **Comprobador XInput**.
- `G11.7` **Backups, restauración en cola, reset selectivo**, **Registro de eventos** filtrable y **exportación de ZIP de diagnóstico redactado**.

---

## 4. Orden de implementación definitivo (6 Olas → 4 Fases en Unificador)

| Fase en Unificador | Olas y Grupos | Entregable usable al terminar la fase |
|---|---|---|
| **1. Motor y drivers** | **Ola 1** (`G0` + `G1`) | Sidecar C# `.NET 10` sin WPF + IPC Rust + asistente VIIPER/USBIP/HidHide (*Reclaim Steam Input*)/FakerInput + modo Nativo directo + convivencia `pad.rs`. |
| **2. DualSense, luz y sensaciones** | **Ola 2 + Ola 3** (`G2` + `G3` + `G4` + `G5` + `G6` + `G7`) | Panel de mandos con batería real y ranuras; **perfiles de color con efectos y sincronización viva con `atmos.ts` y eventos**; **modos por categoría** (Ratón en Novelas, Mando en Juegos); **detector DualSense 3 capas**; perfiles por juego en `GameSettings`; **cambio de perfil con panel táctil/Mute**; **Trigger Lab en 2 niveles**; **Audio Haptics USB/BT** y audio del mando; `QuickMenu` completo y **OSK global**. |
| **3. Editor completo y Nintendo** | **Ola 4 + Ola 5** (`G8` + `G9` + `G10`) | Mapa visual del mando, remapeo, Shift, Macros, Acciones especiales, sticks con **Curvas Bézier en Svelte SVG**, Flick Stick, Touchpad, Giroscopio y soporte completo **Switch 1 y Switch 2** (Pro 2 + Joy-Con 2 + ratón IR + HD Rumble). |
| **4. Red, diagnóstico y verificación** | **Ola 6** (`G11`) | DSU/Cemuhook UDP, DSX UDP mods, puente Sunshine/Moonlight, integraciones avanzadas (OSC/OpenRGB/Game Bar/vJoy), Lecturas en vivo, Salud del mando, Comprobador XInput, Backups/Logs y verificación real con DualSense (USB y BT). |
