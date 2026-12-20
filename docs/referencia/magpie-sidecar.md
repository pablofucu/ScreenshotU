# Sidecar `VisorMagpie` — Referencia técnica para IA

Documentación de arquitectura, configuración, protocolo IPC, compilación, integraciones e invariantes del sidecar nativo de escalado `VisorMagpie.exe` en **Visor de capturas** (Windows x64).

---

## 1. Resumen ejecutivo

- **Qué es:** un ejecutable headless C++20 (`VisorMagpie.exe`) basado en `Magpie.Core` + `Shared` de `Blinue/Magpie`, **sin WinUI ni WinAppSDK**, que escala ventanas de juegos en vivo controlado por Named Pipe desde el proceso Tauri/Rust.
- **Motor principal vs respaldo:**
  - `sidecar` (por defecto en `Config.magpie_backend`): usa `VisorMagpie.exe`. No escribe `config.json` ni reinicia procesos; controla el escalado en vivo.
  - `external` (respaldo explícito en Ajustes): busca `Magpie.exe`, edita su `config.json` (con copia `config.json.bak-visor`) y lo reinicia elevado con `--magpie-restart <exe>`.
- **Licencia:** `Magpie.Core` es **GPL-3.0**. `VisorMagpie.exe` corre aislado fuera de proceso por Named Pipe y lleva `NOTICE.txt` en `dist/win-x64/`. No enlazar `Magpie.Core` directamente dentro de Rust/Tauri.
- **Plataforma:** solo Windows x64. En `#[cfg(not(windows))]`, `src-tauri/src/magpie.rs` compila stubs no-op que devuelven error `"Magpie solo existe en Windows"`.
- **Decisiones fijas de diseño:**
  - Se empaqueta la carpeta `effects/` completa de `Blinue/Magpie` (incluidos los shaders `CuNNy2`).
  - **Sin `TouchHelper.exe`:** `out.IsTouchSupportEnabled(false)` está forzado siempre en `main.cpp`. El táctil en tablet lo gestiona `src-tauri/src/stream_touch.rs`.
  - **Sin barra de herramientas ni atajos de Magpie:** `fullscreenInitialToolbarState = ToolbarState::Off`, `windowedInitialToolbarState = ToolbarState::Off`, y atajos puestos a `"-"`.
  - **Clase de ventana conservada:** se mantiene `Window_Magpie_967EB565-6F73-4E94-AE53-00CC42592A22` para compatibilidad con capturas, `platform.rs` y `stream_touch.rs`.

---

## 2. Mapa de ficheros (fuente de verdad)

| Área | Fichero | Responsabilidad |
|---|---|---|
| Pin upstream | `sidecar/visor-magpie/upstream.json` | Repo, tag (`v0.13.0`) y commit exacto de `Blinue/Magpie` |
| Dependencias C++ | `sidecar/visor-magpie/conanfile.txt` | Conan (`MSBuildDeps`, sin `kuba-zip`) |
| Dependencias NuGet | `sidecar/visor-magpie/VisorMagpie/packages.config` | `Microsoft.Windows.CppWinRT` y `WIL` |
| Proyecto MSBuild | `sidecar/visor-magpie/VisorMagpie/VisorMagpie.vcxproj` | Enlaza `VisorMagpie` contra `Magpie.Core.vcxproj` |
| Manifiesto | `sidecar/visor-magpie/VisorMagpie/app.manifest` | `PerMonitorV2`, `SegmentHeap`, `longPathAware`, `disableWindowFiltering` |
| Host headless | `sidecar/visor-magpie/VisorMagpie/main.cpp` | CLI, Named Pipe, `DispatcherQueue`, `ScalingRuntime`, callbacks IPC |
| Parches upstream | `sidecar/visor-magpie/patches/01..03-*.patch` | Aplicados idempotentemente por el script de build |
| Aviso licencia | `sidecar/visor-magpie/NOTICE` | Se copia a `dist/win-x64/NOTICE.txt` |
| Script de build | `scripts/build-magpie-sidecar.ps1` | Clona/verifica upstream, aplica parches, NuGet, Conan, MSBuild, staging |
| Tipos puros y plan | `src-tauri/visor-core/src/magpie.rs` | `SidecarCommand`, `SidecarEvent`, `SidecarStartOptions`, `Plan`, `choose()`, `should_accept_native()`, `config_path()` |
| Gestor runtime | `src-tauri/src/magpie.rs` | `SidecarManager` (`SIDE_MGR`), Named Pipe server, UAC, choque con `Magpie.exe`, fallback externo |
| Config y prefs | `src-tauri/visor-core/src/config.rs`, `src-tauri/visor-core/src/userdata.rs` | `magpie_backend`, `magpie_exe`, `capture_magpie`, `MagpiePref`, exclusión con FrameGen |
| Integración app | `src-tauri/src/lib.rs`, `launcher.rs`, `fg.rs`, `quiet.rs`, `stream.rs`, `reader/overlay.rs`, `platform.rs`, `stream_touch.rs` | Hooks de arranque/cierre, EcoQoS, overlay JP, FG, capturas |
| Empaquetado | `src-tauri/tauri.conf.json` | `"../sidecar/visor-magpie/dist/win-x64/": "magpie/"` en `bundle.resources` |
| CI | `.github/workflows/build-windows.yml` | Caché de `dist/win-x64` y `~/.conan2/p`, compilación y tests |

---

## 3. Upstream, compilación y empaquetado

### 3.1 Pin de `Blinue/Magpie` (`sidecar/visor-magpie/upstream.json`)
- Repo: `https://github.com/Blinue/Magpie.git`
- Tag: `v0.13.0`
- Commit: `1a6f6c60cbd448b0e303e704f1225f0a4f3254ce`

### 3.2 Parches aplicados sobre `sidecar/visor-magpie/upstream/`
El script `scripts/build-magpie-sidecar.ps1` los aplica en orden alfabético de forma idempotente (comprueba antes con `git apply --reverse --check`).

1. **`01-headless-no-pri.patch`**
   - Modifica `LocalizationService.cpp` y `OverlayDrawer.cpp`.
   - Elimina llamadas a `winrt::ResourceLoader` / `ResourceContext` (`Magpie/Resources` PRI), que fallan en un ejecutable Win32 sin empaquetado WinUI.
   - `GetLocalizedString()` devuelve `resName`; `GetAppLanguage()` devuelve `L"en-us"`.
2. **`02-cursor-dpi-normalize.patch`**
   - Modifica `CursorDrawer.cpp` y `CursorDrawer.h`.
   - Añade `bool downscaled = false` a `_CursorInfo`.
   - En `_ResolveCursor()`, algunos cursores custom/animados (p. ej. `.ani` de 128×128) devuelven el tamaño bruto del bitmap vía `GetIconInfo()`. El parche los reduce proporcionalmente al tamaño lógico escalado por DPI (`GetSystemMetricsForDpi(SM_CXCURSOR/SM_CYCURSOR, effDpi) * (effDpi / 96.0f)`), ajustando `hotSpot`.
   - Cuando `cursorInfo->downscaled == true`, fuerza filtro bilineal (`D3D11_FILTER_MIN_MAG_MIP_LINEAR`) aunque `cursorScaleFactor == 1.0`.
3. **`03-overlay-exempt-and-rect.patch`**
   - Modifica `ScalingRuntime.{h,cpp}`, `ScalingWindow.{h,cpp}`, `ScalingOptions.h`.
   - Añade `ScalingOptions::exemptOverlayHwnd` y `ScalingRuntime::SetExemptOverlayHwnd(HWND)` (almacenado en `std::atomic<HWND> _exemptOverlayHwnd`).
   - `IsExemptOverlayHwnd(hWnd)` devuelve `true` si `hWnd == exempt`, `IsChild(exempt, hWnd)` o `GetAncestor(hWnd, GA_ROOTOWNER) == exempt`.
   - Evita que el foco en el overlay nativo de lectura JP corte el escalado (lo trata como si el foco siguiera en el juego tanto en `_MessageHandler` como en `_UpdateSrcState`).
   - Añade el callback `ScalingOptions::onDestRectChanged(const RECT& destRect, const RECT& rendererRect)`, invocado desde `_UpdateWindowProps()` justo después de actualizar las propiedades `Magpie.DestLeft/Top/Right/Bottom`.

### 3.3 Dependencias y flags de compilación
- **Conan (`conanfile.txt`):** `fmt/12.1.0`, `spdlog/1.17.0`, `parallel-hashmap/2.0.0`, `rapidjson/cci.20230929`, `muparser/2.3.5`, `yas/7.1.0`, `imgui/1.91.8`, `rapidhash/1.0`. Usa los perfiles del propio upstream (`host-msvc.profile` y `build.profile`). En `Release` pasa `['/GR-','/GL']`; en `Debug`, `['/GR-']`.
- **NuGet (`packages.config`):** `Microsoft.Windows.CppWinRT` `3.0.260818.1` y `Microsoft.Windows.ImplementationLibrary` `1.0.260126.7`. Se restauran con `msbuild upstream/Magpie.slnx -t:Restore -p:RestorePackagesConfig=true`.
- **MSBuild (`VisorMagpie.vcxproj`):**
  - `WindowsTargetPlatformVersion`: `10.0.26100.0`, `SubSystem`: `Windows`, `CppWinRTFastAbi=true`, `CppWinRTOptimized=true`, `CppWinRTGenerateWindowsMetadata=false`.
  - Se compila con `-p:Configuration=$Configuration;Platform=x64;DisablePDB=true;SolutionDir=$upstream\`.
  - `DelayLoadDLLs`: `d3dcompiler_47.dll;Magnification.dll`.
- **Manifiesto (`app.manifest`):** `dpiAwareness = PerMonitorV2`, `heapType = SegmentHeap`, `longPathAware = true`, `disableWindowFiltering = true`, Common Controls v6.

### 3.4 Staging y rutas ignoradas por git
El script copia a `sidecar/visor-magpie/dist/win-x64/`:
- `VisorMagpie.exe`
- `NOTICE.txt` (copia de `NOTICE`)
- `effects/` completo (de `upstream/src/Effects/`, excluyendo `.vcxproj` y `.filters`)
- Elimina cualquier `*.pdb` del directorio de destino.

En `.gitignore` están ignorados: `upstream/`, `**/bin/`, `**/obj/`, `**/packages/`, `dist/`.

### 3.5 Búsqueda del binario en runtime (`find_sidecar_binary`)
En este orden exacto:
1. `<dir_exe_visor>/magpie/VisorMagpie.exe`
2. `<dir_exe_visor>/VisorMagpie.exe`
3. `<resource_dir>/magpie/VisorMagpie.exe`
4. `<cwd>/sidecar/visor-magpie/dist/win-x64/VisorMagpie.exe` (y también `cwd/..`)
5. `<cwd>/sidecar/visor-magpie/upstream/bin/x64/Release/VisorMagpie.exe` (y también `cwd/..`)

### 3.6 CI (`.github/workflows/build-windows.yml`)
- En el job de tests crea carpetas vacías `sidecar/visor-magpie/dist/win-x64` y `sidecar/visor-nexus/dist/win-x64` para que `tauri-build` no falle, y ejecuta `cargo test -p visor-core` + `cargo test --lib -- client stream apollo magpie`.
- En el job de build (`windows-latest`) cachea:
  - `sidecar/visor-magpie/dist/win-x64` por hash de `conanfile.txt`, `upstream.json`, `patches/**`, `VisorMagpie/**`, `NOTICE`, `scripts/build-magpie-sidecar.ps1`.
  - `~/.conan2/p` por hash de `conanfile.txt` y `upstream.json`.
- Si no hay hit en caché de `dist`, instala `conan>=2.0` con Python 3.12 y ejecuta `pwsh -File scripts/build-magpie-sidecar.ps1 -Configuration Release`.

---

## 4. Arranque, CLI y modelo de hilos de `VisorMagpie.exe`

### 4.1 Argumentos CLI (`ParseCli`)
```text
VisorMagpie.exe --pipe \\.\pipe\visor-magpie-<pid>-<seq> --cache-dir <dir> --logs-dir <dir> --parent-pid <pid>
```
- `--pipe` (obligatorio): sin él sale con código `2`.
- `--cache-dir` (opcional): por defecto `<exeDir>\runtime`. Desde Rust se pasa `<st.cache_dir>\magpie`.
- `--logs-dir` (opcional): por defecto `<cacheBase>\logs`. Desde Rust se pasa `<st.config_dir>\logs`.
- `--parent-pid` (opcional): si es `!= 0`, lanza `ParentWatcherProc` haciendo `OpenProcess(SYNCHRONIZE, FALSE, parentPid)` y `WaitForMultipleObjects`.

### 4.2 Códigos de salida de `wWinMain`
- `0`: salida limpia.
- `2`: falta `--pipe`.
- `3`: falló `ConnectPipe` (20 intentos, `WaitNamedPipeW(1000)` si `ERROR_PIPE_BUSY`, `Sleep(100)` en otro caso).
- `4`: falló `CreateEventW` para `stopEvent`.

### 4.3 Inicialización interna
1. **`IncreaseTimerResolution()`:** desactiva `PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION`.
2. **Junction de `effects/`:** crea un directory junction NTFS (`IO_REPARSE_TAG_MOUNT_POINT`) en `<cacheBase>\effects` apuntando a `<exeDir>\effects`, para que `Magpie.Core` pueda usar un `--cache-dir` escribible aunque la app esté instalada en una ruta de solo lectura.
   - Si falla la junction: hace `SetCurrentDirectoryW(exeDir)` y activa `g_forceDisableCaches = true` (desactiva effect cache y font cache en todas las `ScalingOptions`).
3. **Log rotativo:** `<logsBase>\visor-magpie.log` (nivel `info`, 262144 bytes máx., 2 ficheros).
4. **COM/WinRT:** `winrt::init_apartment(winrt::apartment_type::single_threaded)`.
5. **Cola de mensajes:** `PeekMessageW(..., PM_NOREMOVE)` antes de crear hilos secundarios.
6. **Hilos:**
   - **Hilo principal:** dueño de `Magpie::ScalingRuntime` y del bucle `GetMessageW`. Procesa `WM_APP_IPC` (`WM_APP + 1`) vaciando `g_cmdQueue` y `WM_APP_PARENT_EXIT` (`WM_APP + 2`) haciendo `runtime.Stop(); PostQuitMessage(0)`.
   - **`IpcReaderProc`:** lee del pipe con `OVERLAPPED` + `stopEvent`, acumula hasta `\n`, parsea JSON, encola en `g_cmdQueue` y manda `PostThreadMessageW(mainThreadId, WM_APP_IPC, ...)`. Si se cierra el pipe, manda `WM_APP_PARENT_EXIT`.
   - **`ParentWatcherProc`:** vigila el PID padre; si muere, manda `WM_APP_PARENT_EXIT`.
7. **Emisión inicial:** emite `ready` con `version`, `effectsDir` y `hasCunny` antes de entrar al bucle de mensajes.

---

## 5. Protocolo IPC por Named Pipe

- **Transporte:** Named Pipe dúplex, `PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED`, `PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT`, 1 instancia, buffers 64 KiB entrada/salida.
- **Nombre:** `\\.\pipe\visor-magpie-<visor_pid>-<seq>` (donde `seq` es contador atómico desde `1`).
- **Framing:** un objeto JSON UTF-8 terminado en `\n` (NDJSON). Los tipos Rust están en `src-tauri/visor-core/src/magpie.rs` con `#[serde(rename_all = "camelCase")]`.

### 5.1 Comandos (Rust → `VisorMagpie.exe`)

| `cmd` | Campos | Efecto en `main.cpp` |
|---|---|---|
| `"start"` | `gen: u64`, `hwnd: u64`, `force: bool`, `options: SidecarStartOptions` | Actualiza `g_currentGen`, valida `IsWindow(hwnd)` (si no, emite `InvalidSourceWindow`), llama `runtime.Start(hwnd, opts, force)` |
| `"stop"` | `gen: u64` | Actualiza `g_currentGen`, llama `runtime.Stop()` |
| `"toggle"` | `windowed: bool` | Llama `runtime.ToggleScaling(windowed)` |
| `"setExemptHwnd"` | `hwnd: u64` | Llama `runtime.SetExemptOverlayHwnd(hwnd)` (`0` limpia la exención) |
| `"shutdown"` | *(ninguno)* | Llama `runtime.Stop(); PostQuitMessage(0)` |

Campos de `options` (`SidecarStartOptions`, aceptados por `ParseScalingOptions`):
- **Obligatorio:** `effects` (array no vacío; cada elemento tiene `name: string`, opcionales `scalingType: 0..3`, `scale: { x, y }`, `parameters: { [k]: number }`).
- **Booleanos (flags de `ScalingOptions`):** `windowedMode` (def `false`), `disableDirectFlip` (`false`), `disableTopmost` (`false`), `adjustCursorSpeed` (`true`), `allowScalingMaximized` (`false`), `simulateExclusiveFullscreen` (`false`), `is3DGameMode` (`false`), `captureTitleBar` (`false`), `disableFP16` (`false`).
- **Enums string:**
  - `captureMethod`: `"graphicsCapture"` (def) | `"desktopDuplication"` | `"gdi"` | `"dwmSharedSurface"`
  - `multiMonitorUsage`: `"closest"` (def) | `"intersected"` | `"all"`
  - `outputAlignment`: `"center"` (def) | `"leftTop"` | `"top"` | `"rightTop"` | `"left"` | `"right"` | `"leftBottom"` | `"bottom"` | `"rightBottom"`
  - `cursorInterpolationMode`: `"nearestNeighbor"` (def en C++; Rust envía `"bilinear"`) | `"bilinear"`
  - `duplicateFrameDetectionMode`: `"dynamic"` (def) | `"always"` | `"never"`
- **Numéricos / HWND opcionales:** `maxFrameRate` (`> 0`), `cursorScaleFactor` (`>= 0`), `initialWindowedScaleFactor` (`>= 0`), `exemptHwnd` (`u64`).
- **Nota:** `SidecarStartOptions` en Rust solo serializa `effects`, `captureMethod`, `windowedMode`, `adjustCursorSpeed`, `disableDirectFlip`, `cursorInterpolationMode` (si `Some`), `exemptHwnd` (si `Some` y `!= 0`). El resto usa los defaults de `main.cpp`.

### 5.2 Eventos (`VisorMagpie.exe` → Rust)

| `event` | Campos | Uso en Rust |
|---|---|---|
| `"ready"` | `version: "0.13.0"`, `effectsDir: string`, `hasCunny: bool` | Completa el handshake de arranque (`ready_rx.recv_timeout(6s)`) y guarda `has_cunny` |
| `"state"` | `gen: u64`, `state: "idle" \| "scaling" \| "waiting"` | Actualiza `scaling_state`; si `"idle"`, limpia `scaled_rect`. Ignora eventos viejos (`gen != 0 && gen < cur_gen - 1`) |
| `"rect"` | `gen: u64`, `dest: { left, top, right, bottom }`, `monitor: { left, top, right, bottom }` | Guarda `scaled_rect` y emite evento Tauri `"magpie-rect"` (`MagpieRectEvent`). Ignora eventos viejos (`gen != 0 && gen < cur_gen - 1`) |
| `"error"` | `gen: u64`, `code: string`, `message: string` | Ignora si `gen != 0 && gen < cur_gen`. Si `code == "LowIntegrityLevel"`, marca `pending_uac = true` (no emite error todavía). En el resto, emite `"magpie-status"` con mensaje traducido |

### 5.3 Códigos de `error.code` (`ErrorCodeName`)
`NoError`, `InvalidScalingMode`, `TouchSupport`, `Windowed3DGameMode`, `WindowedDesktopDuplication`, `InvalidSourceWindow`, `Maximized`, `LowIntegrityLevel`, `InvalidCropping`, `BannedInWindowedMode`, `ScalingFailedGeneral`, `CaptureFailed`, `CreateFenceFailed`, más `InvalidCommand` (JSON inválido).

---

## 6. Selección de escalado y efectos (`visor-core/src/magpie.rs`)

### 6.1 Función `choose(native, monitor, forced, has_cunny, target) -> Plan`
- Calcula `factor = min(monitor.w / native.w, monitor.h / native.h)`.
- Determina `scale`:
  - `forced = Some(2 | 4)` → usa ese valor.
  - Si no: `factor <= 1.05` → `0` (nativa, no escala); `factor <= 2.2` → `2`; si no → `4`.
- **Modelo principal (`cunny_for(native.h, target)`):**
  - Con `has_cunny == true` (comprueba `CuNNy2/{CuNNy-8x32-NVL, CuNNy-4x16-NVL, CuNNy-fast-NVL, CuNNy-3x12-NVL}.hlsl`):
    - `height <= 800` o (`target == Target::Tablet && height <= 1100`) → `8x32` (`CuNNy2\CuNNy-8x32-NVL`).
    - `height <= 1100` → `4x16` (`CuNNy2\CuNNy-4x16-NVL`).
    - `> 1100` → `fast` (`CuNNy2\CuNNy-fast-NVL`).
    - Si `scale == 4`, añade segundo paso: `CuNNy2\CuNNy-3x12-NVL`.
  - Con `has_cunny == false` (fallback): `Anime4K\Anime4K_Upscale_Denoise_L` y (si `4x`) `Anime4K\Anime4K_Upscale_S`.
- **Paso de ajuste final según `fit = factor / scale`:**
  - `fit < 0.48` → `Bicubic` (`0.5×`, `paramB=0.33`, `paramC=0.33`) + `SSimDownscaler` (`scalingType=1`, `scale=1.0`, `oversharp=1.0`) → sufijo `· SSim2`.
  - `fit < 0.998` → `SSimDownscaler` (`scalingType=1`, `scale=1.0`, `oversharp=1.0`) → sufijo `· SSim`.
  - `fit > 1.002` → `Lanczos` (`scalingType=1`, `scale=1.0`, `ARStrength=0.75`) → sufijo `· Lanczos`.
  - `0.998..=1.002` → sin paso extra.
- **`to_sidecar_options_with_overlay(reader_overlay, exempt_hwnd)`:**
  - Devuelve `None` si `scale == 0` o `effects` está vacío.
  - Fija `capture_method = "graphicsCapture"`, `windowed_mode = false`, `adjust_cursor_speed = true`, `disable_direct_flip = reader_overlay`, `cursor_interpolation_mode = Some("bilinear")`, `exempt_hwnd = exempt_hwnd.filter(|&h| h != 0)`.

### 6.2 Protección contra encogimiento por DPI (`should_accept_native`)
Evita que una ventana encogida accidentalmente (p. ej. Kirikiri/`PerMonitorV2` al cruzar monitores con distinto DPI) sobrescriba la resolución nativa guardada y dispare `4x`.
- Acepta la medición si es la primera, si iguala o crece en al menos un eje, o si está en `STANDARD_RESOLUTIONS` (de `640×480` a `3840×2160`).
- Rechaza si se encoge `< 0.85` en **ambos** ejes hacia un tamaño no estándar.

---

## 7. Ciclo de vida y gestión en Rust (`src-tauri/src/magpie.rs`)

### 7.1 Flujos principales
- **`on_launch(app, game, pids, monitor, target_device, target)`:**
  - Si `fg_enabled` → no escala (y si era `external` y `managed`, desactiva su perfil en `config.json`).
  - Modo `sidecar`: llama `measure(&pids, 120s)` (espera ventana en primer plano con mismo `hwnd`/`native`/`class` estable durante **3 s**, sondeando cada 700 ms) → `settle_window_monitor(w, &list, target_device)` (espera hasta 1600 ms / mueve con `display::move_to_monitor`) → `start_sidecar_for_window()`.
- **`on_mode_changed(app, game_id)`:** solo en modo `sidecar`. Si el juego modificado es el activo, hace `stop_if_running()`, espera `80 ms`, y re-arranca con el nuevo `Plan` en caliente (respetando `stream::is_tablet_streaming()`).
- **`on_stream_reconnected(app, is_tablet)`:** solo en modo `sidecar`. Al reconectar PC ↔ tablet con juego abierto: `stop_if_running()`, espera `120 ms`, resuelve monitor destino (virtual para tablet, ventana principal o monitor primario para PC), `settle_window_monitor`, y re-arranca con el nuevo `Target` y `Plan`.
- **`stop_if_running()`:** envía `stop` pero **mantiene vivo** el proceso sidecar.
- **`on_game_exit()` / `shutdown()`:** envía `shutdown`, señala `stop_event`, `CancelIoEx`, `join` del lector IPC y espera hasta `1200 ms` antes de matar el proceso hijo.

### 7.2 Timeouts clave
| Operación | Timeout |
|---|---|
| `ConnectNamedPipe` esperando a `VisorMagpie.exe` | `8 s` |
| Espera de evento `ready` | `6 s` |
| Detección de `LowIntegrityLevel` tras `start` | `250 ms` |
| Cierre ordenado en `RunningSidecar::close()` | `1200 ms` (luego `kill`) |
| `measure()` esperando ventana estable (3 s) | `120 s` |
| `settle_window_monitor()` | `1600 ms` (+ `150 ms` si mueve) |

### 7.3 Elevación UAC y Job Object
- **Normal (`elevated = false`):** `Command::new(exe)` con `CREATE_NO_WINDOW`, sin stdio, y asignado a un **Job Object** con `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` (garantiza que no quede huérfano si muere el visor).
- **Elevado (`elevated = true`):** cuando `sidecar_start` detecta `pending_uac` (`LowIntegrityLevel`) en el primer intento, mata el sidecar actual y relanza `VisorMagpie.exe` con `ShellExecuteExW` (`lpVerb = "runas"`, `SW_HIDE`). Obtiene su PID con `GetNamedPipeClientProcessId` y lo guarda en `SIDECAR_PID`. En este caso **no** tiene `Child` ni Job Object; depende de `ParentWatcherProc` y `Shutdown`. Si `runas` falla o se cancela, devuelve error legible.

### 7.4 Conflicto con `Magpie.exe` externo
Antes de arrancar el sidecar (`start_sidecar_for_window`):
- Si detecta `Magpie.exe` abierto (`is_running()`), intenta cerrarlo sin UAC (`try_close_external_magpie_non_elevated()`).
- Si sigue abierta una ventana `Window_Magpie_967EB565-6F73-4E94-AE53-00CC42592A22` cuyo PID ≠ `sidecar_pid()` (`external_scaling_window_open()`), aborta con error indicando cerrarlo desde la bandeja y quitarlo del inicio.
- `MagpieStatus.external_running` expone este estado a la UI.

---

## 8. Integraciones con el resto del proyecto

- **`src-tauri/src/quiet.rs`:** `set_children_low()` excluye `crate::magpie::sidecar_pid()` para no bajar `VisorMagpie.exe` a prioridad baja ni aplicar EcoQoS a sus shaders GPU.
- **`src-tauri/visor-core/src/game_mode.rs`:** `"visormagpie.exe"` y `"magpie.exe"` están en la lista de procesos intocables del modo partida.
- **`src-tauri/src/lib.rs`:** llama `magpie::shutdown()` tanto en `RunEvent::Exit` como en `install_panic_hook`. Registra los comandos `set_magpie_mode` y `magpie_status` y el helper `magpie::helper_main` (`--magpie-restart`).
- **Frame Generation (`fg.rs`, `launcher.rs`, `userdata.rs`):** exclusión mutua estricta. Al activar FG se desactiva Magpie (y viceversa); `fg.rs` llama `magpie::stop_if_running()`.
- **Overlay de lectura japonesa (`src-tauri/src/reader/overlay.rs`):**
  - Al activar/desactivar el overlay llama `magpie::set_reader_overlay_state(active, hwnd_u64)`, que actualiza `SIDE_MGR` y envía `setExemptHwnd` en vivo si el sidecar está corriendo.
  - Cuando un juego pertenece a `NOVELS_PLATFORM` y `should_use_overlay(st)` es `true`, `to_sidecar_options_with_overlay` activa `disableDirectFlip: true` para que el overlay pueda dibujarse encima sin que DirectFlip lo oculte.
  - `magpie::active_scaled_rect()` prioriza el `scaled_rect` recibido por IPC (`event: "rect"`) y cae a leer `Magpie.DestLeft/Top/Right/Bottom` + `GetWindowRect` de la ventana `Window_Magpie_*`.
  - `visor_core::jp::overlay::map_magpie_cursor()` mapea coordenadas de cursor origen→escalado usando `dest` y `monitor`.
- **Eventos hacia el frontend:**
  - `"magpie-status"` (`{ id, message, error }`) — escuchado en `src/lib/backend.ts` y `src/lib/controller.svelte.ts`, reenviado por `src/lib/remote.rs`.
  - `"magpie-rect"` (`{ dest, monitor }`) — emitido desde `src-tauri/src/magpie.rs` al recibir `SidecarEvent::Rect`.
- **Capturas y plataforma (`platform.rs`, `capture.rs`, `stream_touch.rs`):** siguen detectando la ventana por clase `Window_Magpie_967EB565-6F73-4E94-AE53-00CC42592A22` y leyendo `Magpie.Dest*`.

---

## 9. Configuración y persistencia

| Dónde | Campo | Valores | Default |
|---|---|---|---|
| `Config` (`visor-core/src/config.rs`) | `magpie_backend` | `"sidecar"` \| `"external"` | `"sidecar"` |
| `Config` | `magpie_exe` | Ruta manual a `Magpie.exe` (`""` = autodetectar) | `""` |
| `Config` | `capture_magpie` | `"scaled"` \| `"source"` | `"scaled"` |
| `MagpiePref` (`userdata.rs`) | `mode` | `"off"` \| `"auto"` \| `"2x"` \| `"4x"` | `"off"` |
| `MagpiePref` | `native`, `monitor`, `class`, `exe`, `summary`, `managed` | Datos medidos y caché de resumen (`managed` solo se usa en modo `external`) | `None` / `false` |

En modo `external`, `config_path()` prefiere `<carpeta>\config\config.json` (portable); si no existe, busca la carpeta `vN` más alta dentro de `%LOCALAPPDATA%\Magpie\config\`. Antes de escribir por primera vez deja `config.json.bak-visor` y guarda atómicamente con `write_atomic`.

---

## 10. Gotchas e invariantes (léelo antes de tocar código)

1. **No cambies `SCALING_WINDOW_CLASS_NAME` (`Window_Magpie_967EB565-6F73-4E94-AE53-00CC42592A22`)** ni las propiedades `Magpie.DestLeft/Top/Right/Bottom`: `platform.rs`, `stream_touch.rs` y el fallback de `read_magpie_window_rect()` dependen de ellas.
2. **No quites `disableDirectFlip: true` cuando hay overlay nativo:** con DirectFlip activo, el swapchain del escalado puede tapar el overlay de lectura JP.
3. **No metas `VisorMagpie.exe` en EcoQoS / prioridad baja:** si tocas `quiet.rs`, conserva la exclusión de `magpie::sidecar_pid()`.
4. **No dependas de `TouchSupportEnabled`:** está forzado a `false` en `main.cpp` porque no se empaqueta `TouchHelper.exe`.
5. **No rompas la correlación `gen`:** cada `start`/`stop` incrementa `SIDECAR_GEN`. Los eventos `state`/`rect` viejos se filtran con `gen < cur_gen - 1` (se permite `cur_gen - 1` porque al hacer `start` tras `stop` pueden llegar transiciones en tránsito) y `error` con `gen < cur_gen`.
6. **Si actualizas `upstream.json`:** revisa que los 3 parches (`01`, `02`, `03`) apliquen limpio, verifica las versiones de `Microsoft.Windows.CppWinRT` / `WIL` en `VisorMagpie.vcxproj` y `packages.config`, y revisa `conanfile.txt` frente a `src/_ConanDeps` del nuevo tag.
7. **La junction NTFS puede fallar** (p. ej. filesystem no-NTFS o permisos raros). El fallback en `main.cpp` ya desactiva cachés (`g_forceDisableCaches = true`) y cambia el cwd a `exeDir`.
8. **No uses `WinUI`/PRI en `VisorMagpie`:** cualquier código nuevo de `Magpie.Core` que llame a `ResourceLoader`/`ResourceContext` necesita parchearse en `patches/`.
9. **Al tocar `SidecarCommand`/`SidecarEvent`/`SidecarStartOptions`:** mantén sincronizado `src-tauri/visor-core/src/magpie.rs` (serde `camelCase`) con `ParseJsonLine` / `ParseScalingOptions` / `Emit*` en `sidecar/visor-magpie/VisorMagpie/main.cpp`.
10. **En tests Rust:** `sidecar_pipe_roundtrip_if_built` en `src-tauri/src/magpie.rs` hace `return` silencioso si `VisorMagpie.exe` no está compilado. No asumas que se ejecutó solo porque el test pasó en verde.
11. **En `sidecar_start`:** `spawn_sidecar_process` con `elevated = true` no tiene Job Object ni `Child`; si se rompe `ParentWatcherProc` o `Shutdown`, el proceso elevado quedaría vivo.

---

## 11. Comandos de compilación y verificación

```powershell
# Compilar sidecar Release (clona upstream, aplica parches, NuGet, Conan, MSBuild y stage a dist/win-x64)
pwsh -File scripts/build-magpie-sidecar.ps1 -Configuration Release

# Iterar rápido sin volver a validar/clonar upstream
pwsh -File scripts/build-magpie-sidecar.ps1 -Configuration Release -SkipUpstreamFetch

# Tests puros del núcleo (plan, IPC serde, config, should_accept_native)
cargo test -p visor-core -- magpie

# Tests del lado Tauri (incluye roundtrip real por Named Pipe si el exe está compilado)
cargo test --manifest-path src-tauri/Cargo.toml --lib -- magpie

# Comprobación del frontend
npm run check
```
