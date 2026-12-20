# Sistema de luces del mando — Especificación técnica para IA

> **Propósito:** Referencia autocontenida del sistema de iluminación LED de mandos en **Visor de capturas** + **VisorNexusEngine** (`sidecar/visor-nexus`). Pensada para que una IA pueda entender, depurar o modificar el sistema sin leer ficheros enteros ni asumir comportamiento obsoleto.
> **Nota:** [`docs/referencia/luces-mandos.md`](luces-mandos.md) existe en el repo pero está **parcialmente desactualizado** (no recoge `harmony`, `HarmonySpread`, `MacroSmooth`, `PlayerLedMode`, `MuteLedMode`, `VisorWindowOpen`, `Flashes`, crossfade ni la envolvente reactiva). Este documento refleja el código fuente actual.

---

## 1. Arquitectura en 4 capas

```
[Svelte UI]                  [Rust / Tauri IPC]            [C# Sidecar]                         [DS4Core / Hardware]
src/components/              src-tauri/src/nexus.rs        sidecar/visor-nexus/VisorNexusEngine DS4Core/DS4Control/DS4LightBar.cs
  NexusLightbarPanel.svelte    nexus_lightbar_config  ──►    Ipc/NexusEngineHost.cs               DS4LightBar.updateLightBar(dev, slot)
src/lib/nexus.svelte.ts        nexus_set_lightbar_config       │                                    │
src/lib/nexus.ts               nexus_lightbar_flash            ▼                                    ▼
src/App.svelte (atmos)         nexus_lightbar_clear          Ipc/LightbarEffectsEngine.cs         DualSenseDevice / DS4 / SwitchPro /
src/quickmenu/TilePad.svelte   nexus_lightbar                  └─► Global.LightbarSettingsInfo[]    JoyCon / DS3 / Switch2 BLE codec
                               flash_if_running()
```

### Mapa de ficheros clave
- **UI del panel:** `src/components/NexusLightbarPanel.svelte` (296 líneas) — pestañas `modes` | `custom` | `dualsense` | `flashes`.
- **Estado, presets y navegación con mando:** `src/lib/nexus.svelte.ts` (L191–340 constantes/presets, L533 estado inicial `nx.lightbar`, L1805–1994 acciones, L3177–3259 gamepad nav).
- **Tipos y wrappers Tauri:** `src/lib/nexus.ts` (L50–52, L116–127, L447–449).
- **Sincronización atmosférica:** `src/App.svelte` (L92–101 `applyUiAtmos` → `syncLightbarAtmos`).
- **Indicador rápido:** `src/quickmenu/TilePad.svelte` (L160–161 punto `lightbarHex`, L180 borde luminoso).
- **Puente Rust:** `src-tauri/src/nexus.rs` (L140–215 structs, L1924–1940 `nexus_lightbar`, L2211–2313 config/flash/clear/`flash_if_running`, L2651 `before_game_launch`).
- **Registro de comandos:** `src-tauri/src/lib.rs` (L1998–2002).
- **Disparadores Rust:** `src-tauri/src/snap.rs` (L95, L152 `"capture"`), `src-tauri/src/achievements.rs` (L1408–1419 `"achievement_*"`).
- **DTOs IPC C#:** `sidecar/visor-nexus/VisorNexusEngine/Ipc/IpcProtocol.cs` (L96, L127–160).
- **Motor de efectos C#:** `sidecar/visor-nexus/VisorNexusEngine/Ipc/LightbarEffectsEngine.cs` (765 líneas).
- **Orquestador C#:** `sidecar/visor-nexus/VisorNexusEngine/Ipc/NexusEngineHost.cs` (L187 init, L1111–1117 RPC, L1160–1254 mute/ventana, L1351–1423 batería/carga/conexión, L3006 dispose).

---

## 2. Contrato de configuración y valores por defecto

Todas las capas intercambian JSON en `camelCase`.

| Campo JSON | Tipo | C# Engine default (`LightbarEffectsEngine.cs:37–58`) | C# DTO default (`IpcProtocol.cs:144–160`) | Clamp / normalización en motor (`SetConfig`) |
| :--- | :--- | :--- | :--- | :--- |
| `mode` | `string` | `"harmony"` | `"auto"` | `Trim().ToLowerInvariant()` (ver §8 drift) |
| `context` | `string` | `"home"` | `"home"` | `"home"` \| `"app"` |
| `r`, `g`, `b` | `u8` (0–255) | `0, 168, 255` | `0, 168, 255` | Sin clamp extra (byte) |
| `speed` | `double` | `1.0` | `1.0` | `[0.2, 4.0]` (si `<= 0`, pasa a `1.0`) |
| `brightness` | `int` | `100` | `100` | `[10, 100]` (si `<= 0`, pasa a `100`) |
| `harmonySpread` | `string` | `"balanced"` | `"balanced"` | `"subtle"` \| `"balanced"` \| `"wide"` (fallback `"balanced"`) |
| `macroSmooth` | `bool` | `true` | `true` | Interpolación HSV coseno entre pasos |
| `playerLedMode` | `string` | `"profile"` | `"profile"` | `"profile"` \| `"slot"` \| `"off"` (fallback `"profile"`) |
| `muteLedMode` | `string` | `"visor"` | `"visor"` | `"visor"` \| `"native"` \| `"always_off"` (fallback `"visor"`) |
| `visorWindowOpen` | `bool` | `true` | `true` | Usado cuando `muteLedMode === "visor"` |
| `flashes` | `object` | todo `true` | todo `true` | Ver tabla de filtros en §5 |
| `macroSteps` | `array` | 3 pasos (`#00B4FF`, `#A855F7`, `#FACC15`, `900ms`) | `[]` | Solo reemplaza si `Count > 0`; cada `durationMs >= 100` |

### Estructura `flashes` (`LightbarFlashFilter`)
- `captures: bool` (default `true`) — bloquea `kind == "capture"`.
- `achievements: bool` (default `true`) — bloquea `kind.StartsWith("achievement")`.
- `battery: bool` (default `true`) — bloquea `kind.StartsWith("battery")` o `kind == "charging"`.
- `system: bool` (default `true`) — bloquea `"profile"`, `"connected"`, `"game_launch"`.
- `allowOverPassthru: bool` (default `true`) — si es `false` y `mode == "passthru"`, bloquea **todos** los destellos no forzados (`bypassFilter == false`).

### API IPC (Rust ↔ Sidecar)
| Comando Tauri | Método RPC Sidecar | Notas |
| :--- | :--- | :--- |
| `nexus_lightbar_config` | `lightbar.getConfig` | Devuelve `LightbarConfigDto` clonado. |
| `nexus_set_lightbar_config` | `lightbar.setConfig` | Aplica config, lanza crossfade si cambió modo/contexto/RGB y `mode != "passthru"`. |
| `nexus_lightbar_flash` | `lightbar.flash` | **No arranca el sidecar.** Si `!is_sidecar_alive()` devuelve `Ok(false)`. |
| `nexus_lightbar_clear` | `lightbar.clear` | Quita override manual de un `slot`. |
| `nexus_lightbar` | `lightbar.override` | Override RGB directo en un `slot` (`useCustomLed = true`). |

Helper interno Rust: `crate::nexus::flash_if_running(app, kind)` — comprueba `is_sidecar_alive()` sin bloquear; si está vivo, hace `std::thread::spawn` y envía `lightbar.flash` con `durationMs: 0, pulses: 0, slot: -1`.

---

## 3. Modos de la barra de luz (9 en motor, 6 principales en UI)

`LIGHTBAR_MAIN_MODES` en UI muestra 6: `harmony`, `auto`, `reactive`, `rainbow`, `macro`, `passthru`.
`LIGHTBAR_MODE_ORDER` incluye además: `solid`, `breathing`, `battery` (soportados por el motor y el panel de color/personalización).

| Modo | Etiqueta UI | Continuo (timer 16 ms) | Admite color | Admite velocidad | Lógica exacta (`ComputeModeColor`) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `harmony` | Gama del juego | Sí | Atmos (`App.svelte`) | Sí | HSV del RGB base. Si `s0 < 0.15` (monocromo): oscila blanco frío `(215,235,255)` ↔ cálido `(255,230,195)` con `gamma 2.0`. Si no: `h = h0 + spread * sin(t * 1.15 * speed)` (`subtle=20°`, `balanced=40°`, `wide=75°`), `s>=0.7`, `v>=0.85`, `ToVividLed`. |
| `auto` | Color del juego | Solo en `home` | Atmos (`App.svelte`) | Sí (en `home`) | En `home`: arcoíris `36°/s * speed`, `gamma 2.0`. En `app`: estático `ToVividLed(r,g,b)`. |
| `solid` | Color fijo | No (0 CPU) | Sí | No | `ToVividLed(r,g,b)`. |
| `breathing` | Respiración | Sí | Sí | Sí | `raw = 0.5 + 0.5 * sin(t * 2.2 * speed)`, curva cuadrática `floor + (1 - floor) * raw²` (`floor = 0.22` si `brightness <= 20`, si no `0.10`). Tras escalar brillo, suelo perceptual de `max >= 2/255` para evitar deriva de tono en 8 bits. |
| `rainbow` | Arcoíris | Sí | No | Sí | HSV continuo `(t * 52° * speed) % 360°`, `s=1, v=1`, `gamma 2.0`. |
| `reactive` | Reactivo | Sí | Sí | No | Entrada `max(LeftHeavySlowRumble, RightLightFastRumble) / 255`. Envolvente asimétrica: ataque `τ = 0.05s`, decaimiento `τ = 0.22s` (`dt` clamp `[0.004, 0.25]`). Boost `0.20 + 0.80 * clamp(env * 1.35)` + destello cálido `(255*0.28, 220*0.20, 180*0.15) * env`. |
| `battery` | Por batería | Sí | No | No | Si carga: pulso verde `(0, 255*p, 36*p)` con `p = 0.10 + 0.90 * raw²` (`t * 2.6`). Si no carga: HSV `hue = bat * 1.2` (`0°` rojo → `60°` amarillo → `120°` verde), `gamma 2.0`. |
| `macro` | Secuencia | Sí | `macroSteps` | Sí | Ciclo sobre la suma de `max(100, durationMs)`. Si `macroSmooth`: interpolación coseno en camino corto HSV (`LerpHsvShort`). Pasa por `ToVividLed`. |
| `passthru` | Nativo del juego | No (0 CPU) | No | No | Desactiva `useCustomLed` y pone `info.mode = LightbarMode.Passthru`. Cancela crossfade. |

### Reglas de color y transiciones
- **`ToVividLed(r, g, b, boostPeak: true)`**: normaliza al canal máximo, aplica `pow(c, 2.2)` por canal y escala al pico `255.0`. Evita que los LEDs del DualSense/DS4 se vean pastel.
- **Crossfade (`CrossfadeDurationMs = 450`)**: al cambiar modo/contexto/RGB o al terminar un destello (si `mode != "passthru"`), interpola RGB desde `_slotCurrentRgb` con ease-out cúbico `1 - (1 - p)³`.
- **Sincronización atmosférica (`src/App.svelte:98–100`)**:
  - `context = (app.view === 'home' || app.view === 'stats' || app.overlay === 'settings') ? 'home' : 'app'`.
  - Color: `lchToRgb(0.68, 0.19, ((h1 % 360) + 360) % 360)`.
  - `syncLightbarAtmos` **solo actúa** si `nx.engine?.engineRunning` y `mode` es `'auto'`, `'harmony'` o `'reactive'`. Deduplica con clave `${mode}:${context}:${r},${g},${b}`.

### Presets de UI (`src/lib/nexus.svelte.ts`)
- **Muestras de color (`LIGHTBAR_SWATCHES`, 8):** Rojo `#E8384F`, Naranja `#F27A1A`, Amarillo `#F2B807`, Verde `#3BB54A`, Azul Wii U `#00A0D8`, Añil `#3F63E0`, Violeta `#9A4BD8`, Blanco `#FFFFFF`. Elegir una muestra en un modo que no sea `solid`/`breathing`/`reactive` cambia automáticamente el modo a `solid`.
- **Macros (`LIGHTBAR_MACRO_PRESETS`, 4):** `visor` (900 ms × 3), `fire` (750 ms × 3), `ocean` (1000 ms × 3), `neon` (650 ms × 3).
- **Pasos de velocidad (`LIGHTBAR_SPEED_STEPS`):** `0.5, 0.75, 1.0, 1.5, 2.0, 3.0`.
- **Brillo en UI:** pasos de `10%`, rango `[10, 100]`.

---

## 4. Extras exclusivos de DualSense (LED de silencio y 5 LEDs de jugador)

Gestionados en `LightbarEffectsEngine.ApplyDualSenseExtrasLocked(ds, slot)` y reaplicados por `SyncDualSenseExtras()` tras reconexiones/cambios de perfil (`NexusEngineHost.cs:1422`).

### LED de silencio (`muteLedMode`)
| Valor | Comportamiento |
| :--- | :--- |
| `"visor"` *(default)* | `ds.SetProfileMuteLedState(true, _config.VisorWindowOpen)` — encendido mientras la ventana de Visor está abierta. |
| `"always_off"` | `ds.SetProfileMuteLedState(true, false)` — siempre apagado. |
| `"native"` | `ds.SetProfileMuteLedState(false, false)` — cede el LED al firmware/juego. |

### 5 LEDs inferiores de jugador (`playerLedMode`)
| Valor | Comportamiento |
| :--- | :--- |
| `"profile"` *(default)* | Máscara según índice de perfil activo: `ProfileLedMasks = { 0x04, 0x0A, 0x15, 0x1B }` (centro, par interior, 3 alternos, 4 exteriores) módulo 4. |
| `"slot"` | `ds.SetCustomPlayerLedMaskOverride(null)` — usa la máscara estándar del slot DS4Core. |
| `"off"` | `ds.SetCustomPlayerLedMaskOverride(0x00)` — apaga los 5 LEDs. |

---

## 5. Destellos de eventos (13 presets)

Forma de onda: `pulse = 0.5 + 0.5 * cos(frac * pulses * 2π)` sobre `ToVividLed(r, g, b, boostPeak: true)`.
Límites en motor: `durationMs` clamp `[250, 3000]` (0 = preset), `pulses` clamp `[1, 5]` (0 = preset).
**Un único destello global a la vez** (`_flashActive` no tiene cola): un nuevo destello sobrescribe al anterior.

| `kind` | Filtro | Color default `(R,G,B)` | Duración | Pulsos | Disparador real en el repo |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `capture` | `captures` | `(200, 248, 255)` | 800 ms | 2 | `src-tauri/src/snap.rs:95, 152` |
| `achievement_common` | `achievements` | `(59, 130, 246)` | 1100 ms | 2 | `src-tauri/src/achievements.rs:1416` |
| `achievement_uncommon` | `achievements` | `(34, 197, 94)` | 1100 ms | 2 | `src-tauri/src/achievements.rs:1415` |
| `achievement_rare` | `achievements` | `(249, 115, 22)` | 1200 ms | 2 | `src-tauri/src/achievements.rs:1414` |
| `achievement_epic` | `achievements` | `(239, 68, 68)` | 1300 ms | 3 | `src-tauri/src/achievements.rs:1413` |
| `achievement_legendary` | `achievements` | `(168, 85, 247)` | 1400 ms | 3 | `src-tauri/src/achievements.rs:1412` |
| `achievement_platinum` | `achievements` | `(250, 204, 21)` | 1500 ms | 3 | `src-tauri/src/achievements.rs:1409` |
| `connected` | `system` | `(0, 180, 255)` | 650 ms | 1 | `NexusEngineHost.cs:1386` (primera vez que se ve el slot) |
| `charging` | `battery` | `(34, 197, 94)` | 900 ms | 1 | `NexusEngineHost.cs:1395` (flanco `!charging -> charging`) |
| `battery_full` | `battery` | `(34, 210, 110)` | 1000 ms | 1 | `NexusEngineHost.cs:1404` (`charging && bat >= 100`, histéresis `< 95`) |
| `battery_low` | `battery` | `(239, 68, 68)` | 1200 ms | 2 | `NexusEngineHost.cs:1414` (`!charging && 0 < bat <= 15`, histéresis `> 20`) |
| `profile` | `system` | `(56, 189, 248)` | 600 ms | 1 | Cambio rápido de perfil (`CycleQuickSwitchProfile`) |
| `game_launch` | `system` | `(168, 85, 247)` | 800 ms | 1 | **Definido en motor y UI, no conectado automáticamente** en `before_game_launch` |

*Fallback* para `kind` desconocido: blanco `(255, 255, 255)`, 800 ms, 2 pulsos (pasa el filtro devolviendo `true`).

---

## 6. Frecuencia, hardware, prioridades y modos de juego

### Tasa de refresco y rendimiento
- Timer interno único de `16 ms` (~60 Hz). **Se detiene por completo** (`Timeout.Infinite`, 0 CPU) cuando `!_flashActive && !AnyXfadeActiveLocked() && !IsContinuousModeLocked()`.
- Rate limit por conexión (`ApplySingleFrameLocked:406–413`):
  - **USB:** mínimo `16 ms` (~60 FPS).
  - **Bluetooth:** mínimo `33 ms` (~30 FPS).
- Máximo `8` slots simultáneos (`Global.MAX_DS4_CONTROLLER_COUNT`).
- Cada envío escribe en `Global.LightbarSettingsInfo[slot]` y llama a `DS4LightBar.updateLightBar(dev, slot)` (conserva `chargingType = 0` y `flashAt = 0` mientras el motor pinta).

### Jerarquía de prioridad en `DualSenseDevice`
1. `PreviewLightbar` (vista previa temporal).
2. `DualSenseDsxOverlay` (DSX UDP puerto 6969 en modo `playstation`; barra, jugador y mute independientes).
3. Perfil / `LightbarEffectsEngine` (`UseProfileLightbar = true`, fusionado en Audio Haptics V5 vía `NexusLightbarReportComposer`).
4. Juego nativo (`UseProfileLightbar = false`, salvo que el juego libere LEDs con el bit `0x08`).
*Nota:* Si `OpenRGB` está activo (`Global.openRGBSyncEnabled`) y hay color para el slot, `DS4LightBar` lo antepone.

### Restricciones por tipo de mando
- **DualSense / Edge:** Barra RGB + 5 LEDs de jugador (`0x10`) + Mute LED (`0x01`). Por BT viaja por canal V5 con `DualSenseBluetoothAudioPacer` (deduplica color para ahorrar ancho de banda).
- **DS4:** Barra RGB directa y parpadeo (`LightBarFlashDurationOn/Off`). Sin LEDs de jugador ni mute.
- **DS3:** Sin barra RGB; 4 LEDs de jugador según batería.
- **Switch Pro / Joy-Con:** Sin barra RGB; 4 LEDs de jugador (`0x30`) + LED Home (`0x38`, solo en Joy-Con **derecho**).
- **Switch 2 / Joy-Con 2:** Sin barra RGB; 4 LEDs por BLE (`0x09` / `0x07`), máscara estricta `0x00–0x0F`.

### Restricciones por modo de juego (`before_game_launch` / `native.enter`)
- **`native`:** libera el DualSense físico de HidHide y desenchufa VIIPER. El juego controla el mando y la luz.
- **`playstation`:** DualSense virtual + DSX UDP; si el juego gestiona su propio feedback (`gameOwnsFeedback`), usa `LightbarMode = Passthru`.
- **Inmersivo / Lectura / Básico:** `ViiperX360` + `LightbarMode = DS4Win` (control total del motor).

---

## 7. Inconsistencias y trampas conocidas (leer antes de editar)

1. **Drift del modo por defecto (`harmony` vs `auto`):**
   - `LightbarEffectsEngine.cs:39` y `resetNexusLightbar()` (`nexus.svelte.ts:1910`) usan `"harmony"`.
   - `IpcProtocol.cs:146` y el estado inicial en `nexus.svelte.ts:533` usan `"auto"`.
   - `NexusLightbarConfig` en Rust (`nexus.rs:188`) deriva `Default`, así que `mode` es `""` si se construye en Rust sin rellenar.
2. **El estado inicial `nx.lightbar` en TS omite campos nuevos:** no incluye `harmonySpread`, `macroSmooth`, `playerLedMode`, `muteLedMode`, `visorWindowOpen` ni `flashes` hasta que llega la primera respuesta de `nexus_lightbar_config`.
3. **Destello `game_launch` huérfano:** existe el preset en C# y en `LIGHTBAR_FLASH_PRESETS`, pero `before_game_launch` en `nexus.rs` no llama a `flash_if_running(app, "game_launch")`.
4. **No hay cola de destellos:** disparar dos `TriggerFlash` seguidos cancela el primero inmediatamente.
5. **Perfil vacío rompe el pipeline de LEDs:** `NexusEngineHost` fuerza `"Default"` si `Global.ProfilePath[i]` está vacío; no quitar esa salvaguarda.
6. **Reset no actualiza `macroSteps`:** `resetNexusLightbar()` (`nexus.svelte.ts:1909–1921`) no reenvía `macroSteps` (conserva los del motor).
7. **Overrides manuales:** `nexus_lightbar` fija `useCustomLed = true`; requiere `nexus_lightbar_clear` para liberar el slot.

---

## 8. Checklist rápido para modificar este sistema

- ¿Añades un campo a la config? Tocar los **4 sitios** en paralelo: `IpcProtocol.cs` (`LightbarConfigDto`), `LightbarEffectsEngine.cs` (`_config`, `SetConfig`, `CloneConfig`), `src-tauri/src/nexus.rs` (`NexusLightbarConfig` con `#[serde(default)]`), y `src/lib/nexus.ts` (`NexusLightbarConfig`).
- ¿Añades un modo nuevo? Actualizar `ComputeModeColor`, `IsContinuousModeLocked` (si anima), `LIGHTBAR_MAIN_MODES`/`LIGHTBAR_MODE_ORDER`/`LIGHTBAR_MODE_LABEL`/`LIGHTBAR_MODE_DESC`, `lightbarSupportsColor`/`lightbarSupportsSpeed`, `syncLightbarAtmos` (si usa color de app) y `modeBarStyle` en `NexusLightbarPanel.svelte`.
- ¿Añades un destello? Añadir caso en `ResolveFlashPreset`, categoría en `IsFlashAllowedLocked`, entrada en `LIGHTBAR_FLASH_PRESETS` y llamada a `flash_if_running` (Rust) o `_lightbar.TriggerFlash` (C#).
- ¿Cambias lógica de LEDs en C#? Respetar el lock `_lock`, no emitir `DS4LightBar.updateLightBar` si el color no cambió (salvo `force: true`), y mantener `33 ms` mínimo en Bluetooth.
- **No tocar** las categorías de la biblioteca ni las migraciones de BD existentes (`CLAUDE.md`).
