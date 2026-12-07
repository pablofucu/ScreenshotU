# Frame Generation (Lossless Scaling + OptiScaler) y HUD nativo

Plan del 7-dic-2026. Integra generación de fotogramas dual (**Lossless Scaling** ya instalado para emuladores y juegos antiguos/universales + **OptiScaler** descargable bajo demanda para juegos PC Single-Player DX12), telemetría de rendimiento con FPS en tiempo real, monitorización/control desde el menú sobre el juego y un **HUD nativo fijable**.

## Decisiones cerradas con Pablo

1. **HUD fijado nativo (1A):** ventana ligera nativa de Windows (GDI/Direct2D layered en Rust, ~0 MB VRAM y ~1 MB RAM), respetando «Juego primero» (`docs/planes/juego-primero.md`).
2. **Formato y persistencia del HUD:** cuadradito en una esquina elegible con modo **compacto** o **completo**; al empezar la siguiente partida arranca **desactivado** (no se queda fijado entre partidas, sí recuerda esquina y densidad).
3. **Sin dependencia de RTSS:** implementación nativa para limitación de FPS y telemetría:
   - **Prohibido inyectar DLLs limitadoras propias** (riesgo Anti-Cheat).
   - **Lossless Scaling (`FPS_base`):** limitador nativo por driver en pre-arranque (**NVAPI DRS** por perfil de `.exe`, restaurando al salir; capa desacoplada lista para AMD ADLX) + guía calculada exacta como fallback.
   - **OptiScaler (`FPS_final`):** limitador interno nativo `FramerateLimit` en `OptiScaler.ini` (sincronizado con Reflex / Anti-Lag 2 / XeLL).
   - **Telemetría de FPS (sin inyección):** sesión ETW nativa en Windows (`Microsoft-Windows-DXGI` / `D3D9`) cuando haya permisos, con fallback transparente a PresentMon CLI (`--output_stdout`, sin admin) ya presente en el sistema.
4. **Exclusión mutua total con Magpie:** activar Frame Generation en un juego desactiva Magpie para esa sesión y en preferencias; activar Magpie desactiva FG (manteniendo los ajustes guardados y permitiendo desinstalar OptiScaler limpiamente).
5. **Óptica de producto:** FG desactivado por defecto en juegos nuevos (opt-in juego a juego), terminología técnica gamer (`Frame Gen 2×`, `Rescate 4K`, `Adaptive FG`, `Desbloqueo 30/60`, `LSFG 3.1`, `Flow Scale`, `Performance Mode`) y sección **Avanzado** colapsada. Fuera de alcance: FG a nivel de driver (Smooth Motion / AFMF).

## Esquema real verificado de `Settings.xml` (Lossless Scaling)

Verificado sobre `%LOCALAPPDATA%\Lossless Scaling\Settings.xml` (versión en español instalada en el equipo):

| Concepto | Etiqueta real en `Settings.xml` | Notas |
|---|---|---|
| Atajo y modificadores | `<Hotkey>` (`U`) + `<HotkeyModifierKeys>` (`Shift`) | Dos nodos separados (`[Flags]` separados por espacio) |
| Bandeja | `<MinimizeToTray>`, `<CloseToTray>`, `<StartAsAdmin>` | Asegurar `<MinimizeToTray>true</MinimizeToTray>` |
| Perfil base | Primer `<Profile>` sin `<Path>` | `<Title>` está localizado (`Por defecto` / `Default`) |
| Frame Generation | `<FrameGeneration>` (`LSFG3` / `Off`) | |
| Modo LSFG 3.1 | `<LSFG3Mode1>` (`FIXED` / `ADAPTIVE`) | Lleva sufijo `1` y mayúsculas |
| Multiplicador / Objetivo | `<LSFG3Multiplier>` (`2`, `3`), `<LSFG3Target>` (`60` / `Hz - 3`) | Nodos separados para Fixed vs Adaptive |
| Flow Scale | `<LSFGFlowScale>` (`50` / `75` / `100`) | Porcentaje entero |
| Performance Mode | `<LSFGSize>` (`PERFORMANCE` / `BALANCED`) | |
| Escalado | `<ScalingType>` (`Off` / `LS1`), `<LS1Type>`, `<LS1Sharpness>` | Solo `LS1` en Rescate 4K |
| Captura y salida | `<CaptureApi>` (`DXGI` / `WGC`), `<QueueTarget>`, `<SyncMode>`, `<GsyncSupport>`, `<HdrSupport>`, `<MultiDisplayMode>`, `<PreferredGpuId>`, `<DrawFps>` | Preservar siempre nodos desconocidos |

## Fases de implementación

### Fase 1 — Cimientos y escáner
- **BD y tipos (`visor-core/src/framegen.rs`, `db.rs`, `db/data.rs`, `userdata.rs`, `config.rs`):** migración #22 inmutable (`title_framegen`, `optiscaler_manifests`, `fg_session_health`), preferencias con exclusión mutua respecto a Magpie y configuración global (rutas opcionales y preferencias de esquina/densidad del HUD).
- **Escáner y router (`visor-core/src/framegen.rs`):** `AntiCheatDetector`, `GameEngineScanner` (UE4/UE5 `*Win64-Shipping.exe`, `WinGDK`, DLLs DLSS2+/FSR2+/XeSS y DX12), `FrameGenRouter` (decisión de motor, fórmulas VRR/sin VRR y auto-tuning de Flow Scale / QueueTarget / Performance Mode / CaptureApi) y guarda de exclusión con Magpie en `launcher.rs` y `magpie.rs`.
- **Inspector de hardware (`src-tauri/src/hw.rs`):** monitor objetivo real (resolución física DPI-aware y Hz), enumeración DXGI de GPUs (VRAM dedicada + Dual GPU excluyendo WARP), detección HDR Win11 24H2+ (`RtlGetVersion >= 26100` + `ADVANCED_COLOR_INFO_2` anti-ACM), soporte VRR y lectura de HAGS (`HwSchMode`).
- **Pruebas unitarias (`visor-core`):** migración #22, persistencia, exclusión Magpie ⊥ FG, Anti-Cheat, escáner UE5/Game Pass/DLLs, fórmulas VRR y auto-tuning.

### Fase 2 — Lossless Scaling
- **`LosslessLocator` + `SettingsXmlManager` (`visor-core`):** detección Steam AppID `993090`, parcheo quirúrgico del XML real con backup persistente + `dirty` flag + recuperación automática tras crash + escritura atómica + vigilancia de `CorruptedSettingsBackup.xml`.
- **`LosslessProcessOrchestrator` + `WindowFocusMonitor` + `HotkeyDispatcher` (`src-tauri`):** cierre limpio desde bandeja (`EnumWindows` + `WM_CLOSE`), `-StartMinimized`, comprobación UAC/UIPI + tarea programada opcional, máquina de estados coordinada con `quickmenu::is_open()`, detección de overlay LS activo, detección FSE (`SHQueryUserNotificationState`) y `SendInput` seguro.
- **`PreFlightOrchestrator` + `FpsLimiterAdapter` + `EnvironmentHealthChecker` (`src-tauri`):** limitación nativa vía **NVAPI DRS** en pre-arranque con restauración al cierre (sin RTSS y sin inyección propia), saneado del perfil NVIDIA de `LosslessScaling.exe` (`Max Frame Rate = Off`, `Background Max Frame Rate = Off`), detección de overlays conflictivos (Discord / NVIDIA Overlay) y fallback de guía calculada.

### Fase 3 — OptiScaler y ajustes
- **`OptiScalerPackageManager` + `OptiScalerCompatibilityService` + `OptiScalerDeployer`:** descarga oficial desde GitHub (`optiscaler/OptiScaler`, `optiscaler/OptiPatcher`) con SHA-256, caché de compatibilidad sincronizable, selección automática de DLL (`dxgi`/`winmm`/`version`), parcheo y verificación de `OptiScaler.ini` (`FGType`, `HUDfix`, `OverlayMenu=true`, `ForceReflex=2`, `SpoofHAGS`, `FramerateLimit = FPS_final`, `[Log] LogToFile=true`), manifiesto JSON + backup de DLLs previas + desinstalación 1-clic y reparación.
- **Ajustes del juego ([GameSettings.svelte](../../src/screens/GameSettings.svelte), pestaña `Jugar`):** disponible para juegos de PC y emuladores; selector de motor, 4 modos, `Performance Mode`, `FPS Cap`, estado y acciones Instalar/Reparar/Desinstalar de OptiScaler, cambio 1-clic a Lossless Scaling, sección Avanzado colapsada y resumen de salud de última sesión.
- **Ajustes generales ([Settings.svelte](../../src/screens/Settings.svelte)):** estado de Lossless Scaling, GPU/HAGS/VRR, gestión de paquetes OptiScaler y restauración de backup de `Settings.xml`.

### Fase 4 — Telemetría y HUD
- **Telemetría FPS sin inyección ([perf.rs](../../src-tauri/src/perf.rs)):** fuente dual (ETW nativo / fallback PresentMon CLI `--output_stdout`) midiendo `FPS_juego`, `frametime`, `1 % bajos` y `FPS_LS`, más presupuesto VRAM DXGI y lectura incremental de `OptiScaler.log`. Activa solo en comprobación inicial (30 s con FG), con el menú abierto o con el HUD fijado.
- **`FrameGenHealthMonitor`:** reglas `F1`–`F7` con filtro anti falsos positivos y resumen post-sesión en BD.
- **Overlay ([QuickMenu.svelte](../../src/quickmenu/QuickMenu.svelte) + [TilePerf.svelte](../../src/quickmenu/TilePerf.svelte)):** FPS (`base → gen`), `1 % bajos`, `frametime`, CPU/GPU/VRAM/temp, estado FG en vivo + conmutar/reintentar Lossless Scaling desde el menú + botón «Fijar HUD en pantalla» (compacto/completo y esquina).
- **HUD nativo fijado (`src-tauri/src/hud.rs`):** cuadradito nativo ligero (GDI/Direct2D layered), click-through, `WS_EX_NOACTIVATE`, siempre encima (incluso sobre Lossless Scaling), excluido de capturas locales (`WDA_EXCLUDEFROMCAPTURE`, visible en streaming) y reiniciado a desactivado en la siguiente partida.
