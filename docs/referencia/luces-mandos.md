# Funcionamiento de las luces de los mandos: funciones, límites y restricciones

Este documento describe cómo funciona el sistema de iluminación LED de los mandos en **Visor de capturas** y su motor **VisorNexusEngine** (`sidecar/visor-nexus`), incluyendo las capacidades por tipo de mando, los modos disponibles, los destellos automáticos, los límites numéricos/técnicos y las restricciones de prioridad y uso.

---

## 1. Arquitectura general

El control de luces atraviesa cuatro capas:

1. **Interfaz (Svelte / TypeScript):**
   - Panel dedicado en `src/components/NexusLightbarPanel.svelte` y estado/presets en `src/lib/nexus.svelte.ts`.
   - Vista rápida en el QuickMenu (`src/quickmenu/TilePad.svelte`) que muestra el color activo (`lightbarHex`) como punto indicador y borde luminoso.
   - Sincronización automática con la atmósfera visual de la app desde `src/App.svelte` (`syncLightbarAtmos`).
2. **Puente Tauri (Rust):**
   - Comandos IPC en `src-tauri/src/nexus.rs` (`nexus_lightbar_config`, `nexus_set_lightbar_config`, `nexus_lightbar_flash`, `nexus_lightbar`, `nexus_lightbar_clear`) y helper asíncrono no bloqueante `flash_if_running`.
3. **Motor sidecar (C# - `VisorNexusEngine`):**
   - `LightbarEffectsEngine` (`sidecar/visor-nexus/VisorNexusEngine/Ipc/LightbarEffectsEngine.cs`) calcula animaciones, destellos y aplica límites de frecuencia.
   - `NexusEngineHost` (`sidecar/visor-nexus/VisorNexusEngine/Ipc/NexusEngineHost.cs`) gestiona los eventos de batería/carga, cambios rápidos de perfil, sesiones de juego (`native.enter` / `native.exit`) y la configuración Nintendo.
4. **Núcleo de dispositivos (`DS4Core`):**
   - `DS4LightBar.updateLightBar` (`DS4Core/DS4Control/DS4LightBar.cs`) resuelve el color final, batería baja, carga, `OpenRGB` y `LightbarMode` (`DS4Win` vs `Passthru`).
   - Cada clase de dispositivo (`DualSenseDevice`, `SwitchProDevice`, `JoyConDevice`, `DS3Device`, y el códec BLE de Switch 2) traduce ese estado al protocolo HID/BLE físico del mando.

---

## 2. Funciones principales

### 2.1. Modos de barra de luz (`LightbarEffectsEngine`)

El motor ofrece **8 modos** definidos en `LIGHTBAR_MODE_ORDER` (`src/lib/nexus.svelte.ts`) y ejecutados en `LightbarEffectsEngine.ComputeModeColor`:

| Modo | Etiqueta UI | Comportamiento | Admite color | Admite velocidad |
| :--- | :--- | :--- | :--- | :--- |
| `auto` | Automático | En contexto `home` ejecuta un arcoíris fluido (`36°/s × velocidad`, gamma 2.0); en contexto `app` usa el color dominante de Visor (`ToVividLed`). | No (lo fija la app) | Sí (en `home`) |
| `solid` | Sólido | Color fijo elegido por el usuario con calibración vívida (`ToVividLed`). | Sí | No |
| `breathing` | Respiración | Pulso suave continuo con curva perceptual cuadrática (`0.04 + 0.96 * sin²`) para que el encendido y apagado se perciban lineales. | Sí | Sí |
| `rainbow` | Arcoíris fluido | Espectro HSV completo continuo (`52°/s × velocidad`, saturación 1.0, gamma 2.0). | No | Sí |
| `reactive` | Reactivo | Intensidad base al `18%` que escala hasta el `100%` según el máximo entre vibración pesada izquierda y rápida derecha, añadiendo un destello blanco proporcional (`+255 * rumble * 0.25`). | Sí | No |
| `battery` | Por batería | Si está cargando: pulso verde (`0.10` a `1.0`). Si no carga: gradiente HSV de rojo (`0°` al 0%) a amarillo (`60°`) y verde (`120°` al 100%) con gamma 2.0. | No | No |
| `macro` | Macro | Secuencia cíclica de pasos `{ r, g, b, durationMs }` (presets incluidos: *Arcoíris Visor*, *Fuego y oro*, *Océano*, *Neón*). | Usa `macroSteps` | Sí |
| `passthru` | Nativo del juego | Desactiva `useCustomLed` y cambia el slot a `LightbarMode.Passthru` para ceder el control LED al juego. | No | No |

**Calibración de color (`ToVividLed`):** los LEDs RGB físicos de DualSense/DS4 tienden a verse pastel/blanquecinos en PWM lineal cuando los canales secundarios no son cero. El motor normaliza al canal máximo, aplica corrección gamma `2.2` por canal y escala al brillo configurado.

### 2.2. Sincronización atmosférica (`syncLightbarAtmos`)

En `src/App.svelte`, cada cambio de pantalla o color ambiente invoca `syncLightbarAtmos(context, [r, g, b])`:
- Si `mode === 'auto'`, envía el contexto (`home` o `app`) y el RGB dominante al sidecar (evitando envíos duplicados mediante clave en caché).
- Si el usuario eligió cualquier otro modo (`solid`, `breathing`, `rainbow`, etc.), `syncLightbarAtmos` **no** sobrescribe el color ni la configuración del usuario.

### 2.3. Destellos de eventos (`TriggerFlash` / `flash_if_running`)

Los destellos son animaciones transitorias de coseno suave (`0.5 + 0.5 * cos(...)`) que interrumpen temporalmente el modo activo y al terminar restauran automáticamente el estado anterior:

| Evento (`kind`) | Disparador en la app | Color por defecto | Duración | Pulsos |
| :--- | :--- | :--- | :--- | :--- |
| `capture` | Al hacer una captura (`src-tauri/src/snap.rs`) | Celeste `(200, 248, 255)` | 800 ms | 2 |
| `achievement_common` | Logro común (`src-tauri/src/achievements.rs`) | Azul `(59, 130, 246)` | 1100 ms | 2 |
| `achievement_uncommon` | Logro poco común (`achievements.rs`) | Verde `(34, 197, 94)` | 1100 ms | 2 |
| `achievement_rare` | Logro raro (`achievements.rs`) | Naranja `(249, 115, 22)` | 1200 ms | 2 |
| `achievement_epic` | Logro ultra raro (`achievements.rs`) | Rojo `(239, 68, 68)` | 1300 ms | 3 |
| `achievement_legendary` | Logro legendario (`achievements.rs`) | Violeta `(168, 85, 247)` | 1400 ms | 3 |
| `achievement_platinum` | Logro platino (`achievements.rs`) | Oro `(250, 204, 21)` | 1500 ms | 3 |
| `profile` | Cambio rápido de perfil (`CycleQuickSwitchProfile`) | Celeste `(56, 189, 248)` | 550 ms | 1 |
| `battery_low` | Al bajar la batería a `≤ 15%` sin cargar (`NexusEngineHost`) | Rojo `(239, 68, 68)` | 1200 ms | 2 |
| `charging` | Al conectar el cable/carga (`NexusEngineHost`) | Verde `(34, 197, 94)` | 900 ms | 1 |

### 2.4. Integraciones externas

- **DSX UDP (puerto 6969):** en modo `playstation`, `NexusEngineHost` arranca temporalmente el servidor DSX UDP para que mods/juegos envíen efectos de gatillos y barra de luz.
- **OpenRGB (`OpenRGBServer`):** si `Global.openRGBSyncEnabled` está activo y hay un color asignado para el slot en `OpenRGBServer.Instance.TryGetColor`, este reemplaza al color calculado en `DS4LightBar.updateLightBar`.

---

## 3. Capacidades según el tipo de mando

No todos los mandos tienen barra de luz RGB. `NexusEngineHost.GetControllers` solo expone el carril `"Lightbar"` para **DualSense** y **DS4**:

| Mando | Barra RGB | LEDs de jugador | Otros LEDs | Comportamiento específico |
| :--- | :--- | :--- | :--- | :--- |
| **DualSense / DualSense Edge** | Sí (completa) | Sí (`ActivePlayerLedMask`, bit `0x10`) | LED de silencio de micrófono (`MuteLed`, bit `0x01`) | Soporta control de perfil, `Passthru` nativo, superposición DSX (`DualSenseDsxOverlay`) y composición con Audio Haptics V5 (`NexusLightbarReportComposer`). |
| **DualShock 4 (DS4)** | Sí (completa) | No | No | Control directo de color y parpadeo (`LightBarFlashDurationOn/Off`) desde `DS4LightBar`. |
| **DualShock 3 (DS3)** | No | Sí (4 LEDs) | No | Muestra la batería en 4 tramos (`≥75%`: 4 LEDs, `≥50%`: 3, `≥25%`: 2, `<25%`: 1) cuando hay luz activa; el LED 4 parpadea si `LightBarFlashDurationOn/Off > 0`. |
| **Switch Pro / Joy-Con** | No | Sí (4 LEDs inferiores, subcomando `0x30`) | LED del botón Home (subcomando `0x38`) | En Joy-Con, el LED Home solo existe en el **Joy-Con derecho** (`sideType == JoyConSide.Right`). Configurable con `SwitchProHomeLed` / `JoyConHomeLed` (`enableHomeLED`). |
| **Switch 2 / Joy-Con 2** | No | Sí (4 LEDs por BLE) | No | Usa `Switch2BluetoothPlayerLedCodec` (comando `0x09`, subcomando `0x07`) con una máscara estricta de 4 bits (`0x00–0x0F`). |

---

## 4. Límites numéricos y técnicos

| Parámetro | Límite en UI | Límite en Motor (`VisorNexusEngine`) | Notas |
| :--- | :--- | :--- | :--- |
| **Brillo** | `10%` a `100%` (pasos de `10%`) | `Math.Clamp(..., 10, 100)` | En modo `passthru` la UI muestra `"Juego"` y no escala el brillo. |
| **Velocidad** | `0.5×, 0.75×, 1.0×, 1.5×, 2.0×, 3.0×` | `Math.Clamp(..., 0.2, 4.0)` | Afecta a `auto` (en `home`), `rainbow`, `breathing` y `macro`. |
| **Duración de destello** | Presets predefinidos | `Math.Clamp(..., 250, 3000)` ms | Si se pasa `0`, usa la duración por defecto del preset (`600–1500 ms`). |
| **Pulsos de destello** | `1` a `3` según preset | `Math.Clamp(..., 1, 5)` | — |
| **Paso de macro** | `650–1000 ms` según preset | Mínimo `100 ms` por paso | `Math.Max(100, st.DurationMs)`. |
| **Frecuencia de actualización** | — | Tick de `16 ms` (~60 Hz) | **USB:** mínimo `16 ms` (~60 FPS). **Bluetooth:** mínimo `33 ms` (~30 FPS) para no saturar el enlace BT. En modos estáticos (`solid` sin destello, `passthru`, `auto` en `app`), el temporizador se detiene por completo (`0` CPU). |
| **Slots simultáneos** | — | `8` (`Global.MAX_DS4_CONTROLLER_COUNT`) | Cada slot mantiene su propio estado `LightbarSettingsInfo[slot]` y temporizador de envío. |
| **Alerta batería baja** | — | Umbral `≤ 15%` | Histéresis: no vuelve a disparar hasta que el mando cargue o suba por encima del `20%`. |

---

## 5. Restricciones y jerarquía de control

### 5.1. Cuando el motor está detenido
- `flash_if_running` y `nexus_lightbar_flash` comprueban `is_sidecar_alive()`. Si el sidecar `VisorNexusEngine` está apagado, **no** lo arrancan ni bloquean el hilo llamante (sobrecarga cero; devuelven `false` silenciosamente).

### 5.2. Restricciones según el modo de juego (`PadMode` / `native.enter`)
Al lanzar un juego, `before_game_launch` (`src-tauri/src/nexus.rs`) y `native.enter` (`NexusEngineHost.cs`) determinan quién controla el mando y sus luces:
- **Modo Nativo (`native`):** desenchufa la salida virtual VIIPER y libera el DualSense físico de HidHide. El juego toma el control directo del mando y de su barra de luz. Si el juego libera explícitamente la propiedad de los LEDs (bit `0x08` en el reporte), `DualSenseDevice` restaura atómicamente la luz del perfil activo.
- **Modo PlayStation (`playstation`):** crea un DualSense virtual (`ViiperDualSense`) y levanta el servidor DSX UDP. Según `NexusDualSenseSetup`, si el juego gestiona su propio feedback nativo (`gameOwnsFeedback`), se configura `LightbarMode = Passthru` para no pisar la iluminación del juego.
- **Modos Inmersivo / Lectura / Básico:** usan salida `ViiperX360` y `LightbarMode = DS4Win`, manteniendo el control total de `LightbarEffectsEngine` sobre la barra de luz.

### 5.3. Restricciones de perfil y arranque
- Si un slot no tuviera perfil asignado (`Global.ProfilePath[i]` vacío), `ControlService.PrepareConnectedInputControllerAtSlot` fallaría al cargar el perfil y saltaría las actualizaciones de barra de luz, gatillos y Audio Haptics. Para evitarlo, `NexusEngineHost` fuerza `"Default"` al iniciar.

### 5.4. Jerarquía de prioridad en `DualSenseDevice`
Cuando varios subsistemas intentan escribir en los LEDs del DualSense, se aplica este orden de prioridad:
1. **Vista previa temporal (`PreviewLightbar`)**: máxima prioridad mientras dura la prueba.
2. **Superposición DSX / mod (`DualSenseDsxOverlay`)**: controla de forma independiente barra de luz (`ColorField`), LEDs de jugador (`PlayerField`) y LED de micrófono (`MicField`). Al soltar un campo, se restaura el valor subyacente.
3. **Perfil / `LightbarEffectsEngine` (`UseProfileLightbar = true`)**: aplica el color de Visor y lo fusiona en los reportes de Audio Haptics V5 mediante `NexusLightbarReportComposer.ApplyOwned` (activando bits `0x04` para barra y `0x10` para jugador, y limpiando `0x08`).
4. **Juego nativo (`UseProfileLightbar = false`)**: el juego controla los LEDs, salvo que envíe el bit de liberación `0x08`.

### 5.5. Restricciones específicas de Bluetooth (DualSense) y Switch 2
- **DualSense por Bluetooth:** los cambios de barra de luz viajan por el canal combinado V5 coordinado con `DualSenseBluetoothAudioPacer`. Para ahorrar ancho de banda, si el color calculado coincide con `submittedBluetoothLightbarColor`, no se emite un reporte de control adicional. Si la cola del helper está ocupada o falla transitoriamente, `outputDirty` permanece activo para reintentar y no perder el color.
- **Switch 2 por Bluetooth:** el códec `Switch2BluetoothPlayerLedCodec` está cerrado a la operación de LEDs de jugador (comando `0x09`, subcomando `0x07`) y rechaza cualquier patrón fuera de los 4 bits físicos (`(pattern & 0xF0) != 0`), sin exponer escrituras arbitrarias de firmware o memoria.

### 5.6. Restricciones en la interfaz (`NexusLightbarPanel.svelte`)
- Los controles de **color** se ocultan si el modo no es `solid`, `breathing` o `reactive`. Si el usuario elige una muestra de color estando en otro modo (por ejemplo `rainbow` o `auto`), la app cambia automáticamente el modo a `solid`.
- El selector de **macro** solo aparece en modo `macro`.
- El control de **velocidad** solo está habilitado en `auto`, `rainbow`, `breathing` y `macro`; en el resto se muestra `"Fija"`.
- Al usar `nexus_lightbar` (override manual por slot), se fija `useCustomLed = true`; para devolver el slot al comportamiento normal del perfil, es necesario llamar a `nexus_lightbar_clear`.
