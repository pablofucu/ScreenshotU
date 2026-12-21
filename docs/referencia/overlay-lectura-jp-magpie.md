# Overlay de lectura japonesa (modo una pantalla): arquitectura técnica, motor hover y relación con Magpie

Documento de referencia técnica basado en el estado actual del repositorio. Detalla el ciclo de vida de la ventana overlay (`reader-overlay`), el mecanismo de *click-through* + *hover* simultáneo, la proyección de coordenadas entre la ventana fuente y el área escalada, la emulación del cursor software, el puente de mando y la integración a bajo nivel con el sidecar `VisorMagpie.exe`.

> **Archivos fuente principales**
> - Geometría pura y mapeo: [`src-tauri/visor-core/src/jp/overlay.rs`](../../src-tauri/visor-core/src/jp/overlay.rs)
> - Opciones e IPC del sidecar: [`src-tauri/visor-core/src/magpie.rs`](../../src-tauri/visor-core/src/magpie.rs)
> - Ventana nativa y *watcher* de cursor: [`src-tauri/src/reader/overlay.rs`](../../src-tauri/src/reader/overlay.rs)
> - Orquestación Magpie en Rust: [`src-tauri/src/magpie.rs`](../../src-tauri/src/magpie.rs)
> - Frontend Svelte del overlay: [`src/reader/Overlay.svelte`](../../src/reader/Overlay.svelte), [`src/reader/overlay-helpers.ts`](../../src/reader/overlay-helpers.ts), [`src/reader/overlay.css`](../../src/reader/overlay.css)
> - Sidecar C++ y parches de `Magpie.Core`: [`sidecar/visor-magpie/VisorMagpie/main.cpp`](../../sidecar/visor-magpie/VisorMagpie/main.cpp), [`02-cursor-dpi-normalize.patch`](../../sidecar/visor-magpie/patches/02-cursor-dpi-normalize.patch), [`03-overlay-exempt-and-rect.patch`](../../sidecar/visor-magpie/patches/03-overlay-exempt-and-rect.patch)
> - Puente de mando: [`src-tauri/src/pad.rs`](../../src-tauri/src/pad.rs)

---

## 1. Arquitectura general

En modo **una pantalla** (o tele por streaming con `readerMode = "overlay"`, o `"auto"` con `<= 1` monitor), Visor no abre un navegador externo. En su lugar crea una segunda ventana WebView2 transparente (`LABEL = "reader-overlay"`) superpuesta exactamente al monitor físico del juego, comunicada con el backend de lectura por WebSocket (`/ws`) y con Tauri por eventos/comandos IPC.

```mermaid
flowchart LR
    Game["Ventana del juego\n(p. ej. 1280×717 o 4:3)"] -->|"WGC (GraphicsCapture)"| Magpie["VisorMagpie.exe\nWindow_Magpie_967EB565..."]
    Magpie -->|"IPC Named Pipe:\nrect (dest, monitor)"| MagpieRs["src-tauri/src/magpie.rs\nSidecarState"]
    Magpie -.->|"Props Win32:\nMagpie.Src* / Dest*"| OvRs["src-tauri/src/reader/overlay.rs\nreader-overlay-watch (~12 ms)"]
    OvRs -->|"setExemptHwnd (IPC)\nHWND del overlay"| Magpie
    OvRs -->|"Evento Tauri:\nreader-overlay-cursor"| OvUI["src/reader/Overlay.svelte\nWebView2 transparente"]
    OvRs -->|"Evento Tauri:\nreader-overlay-layout"| OvUI
    OvUI -->|"invoke:\nreader_overlay_set_interactive"| OvRs
    OvUI -->|"document.elementsFromPoint"| Dict["Popover de diccionario\n+ cursor SVG software"]
    Pad["src-tauri/src/pad.rs"] -->|"Evento Tauri:\nreader-overlay-pad"| OvUI
```

### Selección del modo
`should_use_overlay(st)` en [`src-tauri/src/reader/overlay.rs`](../../src-tauri/src/reader/overlay.rs#L116-L121) evalúa:
- Si `crate::stream::is_streaming()` o `crate::display::virtual_monitor().is_some()`, fuerza `monitors = 1`.
- Si no, usa `crate::display::monitors().len()`.
- Delega en `visor_core::jp::overlay::resolve_use_overlay(&mode, monitors)`:
  - `"overlay"` → siempre `true`.
  - `"browser"` → siempre `false`.
  - `"auto"` (por defecto) → `monitor_count <= 1`.

---

## 2. Ventana nativa Win32 y por qué no se usa Tauri `set_ignore_cursor_events`

La ventana se construye con `WebviewWindowBuilder` en `build()` ([`overlay.rs`](../../src-tauri/src/reader/overlay.rs#L231-L250)) con:
- `decorations(false)`, `transparent(true)`, `always_on_top(true)`, `skip_taskbar(true)`, `resizable(false)`, `shadow(false)`, `focused(false)`, `visible(false)`.
- Capacidades aisladas en [`src-tauri/capabilities/reader-overlay.json`](../../src-tauri/capabilities/reader-overlay.json) (`core:default`).

### Estilos extendidos (`GWL_EXSTYLE`) manipulados directamente
`imp::apply_window_styles(w, click_through, allow_focus)` ([`overlay.rs`](../../src-tauri/src/reader/overlay.rs#L592-L623)) evita explícitamente `w.set_ignore_cursor_events(...)`:
- En `tao` (Windows), modificar `WindowFlags::IGNORE_CURSOR_EVENT` cuando `WindowFlags::VISIBLE` es `false` (la ventana se crea oculta y se muestra con `SetWindowPos(..., SWP_SHOWWINDOW)`) provoca internamente un `ShowWindow(SW_HIDE)`, ocultando el overlay.
- En su lugar, aplica `SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex)` seguido de `SetWindowPos(..., SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED)`:

| Estado | `WS_EX_TOOLWINDOW` | `WS_EX_TRANSPARENT \| WS_EX_LAYERED` | `WS_EX_NOACTIVATE` | Efecto |
|---|---:|---:|---:|---|
| Reposo sobre el juego (`click_through = true`, `allow_focus = false`) | Sí | Sí | Sí | Todos los clics atraviesan al juego / Magpie. No aparece en Alt-Tab ni roba foco. |
| Sobre región interactiva (`click_through = false`, `allow_focus = false`) | Sí | No | Sí | Captura clics en botones del popover, barra de herramientas, cajón o tiradores de calibración **sin activar la ventana ni robar foco**. |
| Modal de entrada (`allow_focus = true`) | Sí | No | No | Permite escribir texto (ej. `HookPanel`, `AnkiModal`). Al cerrarse, `restore_focus(game_hwnd)` llama a `SetForegroundWindow(game_hwnd)`. |

> **Nota sobre `WS_EX_LAYERED`:** el código activa y desactiva conjuntamente `WS_EX_TRANSPARENT | WS_EX_LAYERED` (`ct_bits`) cuando conmuta `click_through`, asegurando que el *hit-testing* de la ventana transparente sea inmediato al pasar de reposo a interactivo y viceversa.

### Afinidad de captura (`SetWindowDisplayAffinity`)
`sync_affinity(hwnd)` ([`overlay.rs`](../../src-tauri/src/reader/overlay.rs#L575-L587)):
- En local (`!is_streaming() && virtual_monitor().is_none()`): aplica `WDA_EXCLUDEFROMCAPTURE` para que las capturas locales del visor salgan limpias sin el overlay.
- En streaming o monitor virtual: aplica `WDA_NONE` para que el overlay sea visible en el vídeo enviado al cliente.
- Se cachea en `LAST_AFF_HWND` / `LAST_AFF_VAL` para no invocar la API en cada *tick*.

### Posicionamiento y mantenimiento `HWND_TOPMOST`
- `place_and_show(w, monitor)` usa `SetWindowPos(hwnd, Some(HWND_TOPMOST), monitor.left, monitor.top, monitor.width(), monitor.height(), SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW)`.
- Cada ~300 ms, `keep_topmost(w)` inspecciona `GetWindow(hwnd, GW_HWNDPREV)`. Si existe una ventana previa con `WS_EX_TOPMOST`, reasienta el overlay arriba sin robar foco.

---

## 3. Motor de *hover* con *click-through* simultáneo

El problema técnico fundamental en una pantalla única con `WS_EX_TRANSPARENT` es que **Windows no entrega eventos `mousemove`/`pointermove` a una ventana *click-through***. Por eso, en Tauri (`isTauri === true`), `Overlay.svelte` **ignora** el `onpointermove` para *hover* y delega completamente en el hilo nativo `reader-overlay-watch`.

### 3.1 Hilo `reader-overlay-watch` en Rust
Arrancado por `start_watcher()` ([`overlay.rs`](../../src-tauri/src/reader/overlay.rs#L252-L367)), controlado por los atómicos `VISIBLE` y `WATCHER`:
- **Periodo real:** `std::thread::sleep(Duration::from_millis(12))` (≈ 83 Hz; *nota:* el comentario de cabecera del fichero menciona «cada 30 ms», pero la implementación duerme 12 ms).
- En **cada iteración**:
  1. Llama a `imp::visual_cursor_and_shift(ticks % 25 == 0)`, refrescando el caché del `HWND` de Magpie cada 25 *ticks* (≈ 300 ms).
  2. Comprueba si el punto físico `(px, py)` cae dentro de alguna región de `st.interactive_rects`.
  3. Calcula `want_ct = !(st.calibrating || st.allow_focus || over_hit)`.
  4. Si `want_ct != prev_ct` o `allow_focus != prev_focus`, despacha al hilo principal `imp::apply_window_styles(...)` (y `imp::restore_focus(...)` si se acaba de salir de un modal).
  5. Si el punto está dentro de `mon`, calcula:
     - `software_cursor = magpie_visible && want_ct`
     - Deduplicación por tupla `last_pt: Option<(i32, i32, bool, bool)>` (posición física + `shift` + `software_cursor`).
     - Conversión física → lógica CSS relativa al monitor:
       $$x = \frac{\text{round}((p_x - \text{mon.left}) / s \times 100)}{100}, \quad y = \frac{\text{round}((p_y - \text{mon.top}) / s \times 100)}{100}$$
       con `scale = dpi.max(0.5)`.
     - Emite `reader-overlay-cursor` hacia `reader-overlay`.
- **Cada 25 *ticks* (≈ 300 ms):**
  - Re-ejecuta `imp::detect_layout(&pids)` para detectar cambios de monitor, resolución o `DestRect` de Magpie.
  - Si cambia el layout, el `GetWindowRect` no coincide con `mon`, la ventana fue ocultada o varía `GetDpiForWindow`, reposiciona, asegura `TOPMOST` y emite `reader-overlay-layout`.

### 3.2 Resolución de regiones interactivas (el «truco» del click-through selectivo)
En [`Overlay.svelte`](../../src/reader/Overlay.svelte#L590-L650), `syncInteractiveRegions()` se ejecuta en un `requestAnimationFrame` disparado por un `$effect` que observa `calibrating`, `drawerOpen`, `drawerPinned`, `activeWord`, `activeAnchor`, `modalOpen`, `ovRect`, `gameLogical` y `boxHidden`.

Envía a `reader_overlay_set_interactive` únicamente los rectángulos lógicos donde **sí** se necesita recibir clics:

| Modo / elemento | ¿Incluido en `interactive_rects`? | Padding |
|---|---:|---:|
| Área de texto japonés (`.ov-text-area`) | **No** (en lectura normal) | — |
| Caja completa (`.ov-box`) en calibración | Sí | +12 px |
| Banner de calibración (`.ov-calib-banner`) | Sí | +4 px |
| Barra de herramientas (`.ov-tools`: A−, A+, Calibrar, Furi, Traducir, Hook, Panel) | Sí (si no calibra) | +6 px |
| Pestaña del borde derecho (`.ov-hot-edge`) | Sí (si `!drawerOpen && !calibrating`) | +4 px |
| Cajón lateral (`.ov-drawer`) | Sí (si `drawerOpen`) | +4 px |
| Popover de diccionario (`.ov-pop`) | Sí (si `activeWord && popEl`) | +10 px |

En el comando Rust `reader_overlay_set_interactive` ([`overlay.rs`](../../src-tauri/src/reader/overlay.rs#L391-L425)):
- Actualiza `INTERACTIVE_OPEN = panel_open || calibrating || allow_focus` (usado por el puente de mando en `pad.rs`).
- Convierte cada `LogicalRect` a píxeles físicos absolutos sumando `mon.left` / `mon.top`.
- Evalúa **al instante** `over_now` con `visual_cursor_and_shift(false)` para retirar `WS_EX_TRANSPARENT` sin esperar al siguiente *tick* del *watcher* si el popover acaba de abrirse bajo el cursor.

### 3.3 Detección de palabras, puente anti-cierre y borde caliente en `Overlay.svelte`
`handleCursorMove(x, y, shift, softwareCursor)` ([`Overlay.svelte`](../../src/reader/Overlay.svelte#L505-L588)) sigue este orden exacto:

1. **Ignora si hay arrastre activo (`if (dragState) return`).**
2. **Borde caliente derecho (`x >= viewW - 22`):**
   - Abre el cajón lateral si estaba cerrado y no está calibrando.
   - Si el cajón está abierto y no fijado (`!drawerPinned && !modalOpen`), lo mantiene abierto mientras el cursor esté sobre `drawerEl` (+16 px) o el borde derecho; si sale, programa el cierre en **260 ms**.
3. **Barra de herramientas (`toolsHot`):**
   - Comprueba si el cursor está dentro de `toolsEl` (+10 px) para elevar su opacidad y ocultar el cursor software.
4. **Cálculo de `overBox`:**
   - `!boxHidden && rectContains(boxEl, x, y, 4)`.
   - Si `calibrating || modalOpen || boxHidden`, oculta `swCursor` y retorna.
5. **Popover activo y puente de cursor anti-cierre:**
   - Si el cursor entra en `popEl` (+14 px): oculta `swCursor`, cancela `closePopTimer` y retorna (mantiene abierto el popover para clicar `+ Anki` / `Ya la sé` / `Cerrar`).
   - Si está dentro del *bounding box* envolvente entre `activeAnchor` y `popEl` (`-10/+10` horizontal, `-6/+6` vertical): cancela `closePopTimer`, pero **continúa** hacia `elementsFromPoint` para permitir saltar con suavidad a una palabra distinta dentro del puente.
6. **Hit-testing DOM virtual:**
   - Ejecuta `document.elementsFromPoint(x, y)` y busca el primer elemento `<HTMLElement>` con clase `.w` y `dataset.i != null`.
   - Este paso funciona aunque la ventana tenga `WS_EX_TRANSPARENT`, porque las coordenadas llegan sintetizadas desde el *watcher* Rust.
7. **Actualización de `swCursor`:**
   - `visible = softwareCursor && overBox && !toolsHot`
   - `onWord = !!wordEl`
8. **Regla `hoverMode` (`direct` | `shift`):**
   - Si se detecta una palabra y `ovRect.hoverMode === 'shift' && !shift`, programa cierre en **180 ms** (si no está fijado por mando) y retorna.
   - Si es una palabra nueva (`activeWord?.tok !== w.tok`), llama a `openWordAtTok(tokIdx, false)`.
   - Si es la misma palabra, cancela `closePopTimer`.
   - Si no hay palabra bajo el cursor y el popover no está fijado por mando (`!popPinnedByPad`), programa cierre en **240 ms**.

> **Reinicio automático al avanzar frase:** cuando llega una nueva línea por WebSocket en `addLine()` ([`Overlay.svelte`](../../src/reader/Overlay.svelte#L284-L297)), se ejecuta `closePopoverImmediate()`, `selId = null`, `trShown = false` y `lostOpen = false`.

---

## 4. Relación exacta con `VisorMagpie` (escalado, foco, cursor y geometría)

La convivencia con el sidecar `VisorMagpie.exe` (`Magpie.Core` v0.13.0) resuelve **cuatro problemas críticos** que ocurrirían con un Magpie estándar o sin parches.

### 4.1 Desactivar Direct Flip y pasar `exempt_hwnd`
En `start_sidecar_for_window()` ([`src-tauri/src/magpie.rs`](../../src-tauri/src/magpie.rs#L383-L396)):
- Se calcula `use_reader_overlay = ov_active || game_uses_reader_overlay(&st, game_id)` (solo para títulos de la plataforma `NOVELS_PLATFORM`, es decir, `jvn`).
- `Plan::to_sidecar_options_with_overlay(use_reader_overlay, exempt_hwnd)` ([`visor-core/src/magpie.rs`](../../src-tauri/visor-core/src/magpie.rs#L156-L177)) construye:
  - `capture_method: "graphicsCapture"`
  - `windowed_mode: false`
  - `adjust_cursor_speed: true`
  - `disable_direct_flip: reader_overlay` → impide que la presentación Direct Flip de Windows salte la composición de DWM y oculte/parpadee el overlay WebView2.
  - `cursor_interpolation_mode: Some("bilinear")` → evita el cursor serrado al escalar.
  - `exempt_hwnd: exempt_hwnd.filter(|&h| h != 0)` → se envía tanto al arrancar como en vivo con `SidecarCommand::SetExemptHwnd { hwnd }` desde `set_reader_overlay_state(active, hwnd)`.

### 4.2 Exención de HWND en `Magpie.Core` (`03-overlay-exempt-and-rect.patch`)
Sin este parche, interactuar con un botón o modal del overlay haría que Magpie interpretase que la ventana del juego perdió el primer plano y **cancelaría el escalado**.

El parche [`03-overlay-exempt-and-rect.patch`](../../sidecar/visor-magpie/patches/03-overlay-exempt-and-rect.patch) añade un `static inline std::atomic<HWND> _exemptOverlayHwnd` en `ScalingWindow` y lo comprueba con:

```cpp
bool ScalingWindow::IsExemptOverlayHwnd(HWND hWnd) noexcept {
    const HWND exempt = _exemptOverlayHwnd.load(std::memory_order_relaxed);
    if (!exempt || !hWnd) return false;
    return hWnd == exempt
        || IsChild(exempt, hWnd)
        || GetAncestor(hWnd, GA_ROOTOWNER) == exempt;
}
```

Se integra en dos puntos clave de `ScalingWindow.cpp`:
1. **`_MessageHandler`:** cuando se hace clic en el overlay o en los bordes negros, no fuerza `_srcTracker.SetFocus()` si `IsExemptOverlayHwnd(hwndForground)` es verdadero.
2. **`_UpdateSrcState`:** si `GetForegroundWindow()` pertenece al overlay exento, sustituye `hwndFore = _srcTracker.Handle()`. De cara a la máquina de estados de `Magpie.Core`, el juego sigue en primer plano y el escalado **no se interrumpe ni siquiera al escribir en `HookPanel` o `AnkiModal`**.

En [`sidecar/visor-magpie/VisorMagpie/main.cpp`](../../sidecar/visor-magpie/VisorMagpie/main.cpp#L682-L683), el comando IPC `{"cmd":"setExemptHwnd","hwnd":...}` actualiza en vivo `runtime.SetExemptOverlayHwnd(cmd.hwnd)` sin reiniciar el escalado.

### 4.3 Mapeo del cursor atrapado (`Magpie.Src*` → `Magpie.Dest*`)
Cuando Magpie escala en pantalla completa con captura de ratón, **el cursor real del SO queda confinado dentro del rectángulo de la ventana fuente** (`Magpie.Src*`), no en las coordenadas visuales de la pantalla escalada (por ejemplo, una novela de 1274×717 en `(659, 446)` escalada a 3840×2160).

En [`overlay.rs`](../../src-tauri/src/reader/overlay.rs#L713-L747), `visual_cursor_and_shift()` detecta esta situación:
1. Localiza la ventana `Window_Magpie_967EB565-6F73-4E94-AE53-00CC42592A22`.
2. Comprueba si Magpie está capturando el ratón:
   ```rust
   let capturing = (GetWindowLongPtrW(mh, GWL_EXSTYLE) & WS_EX_TRANSPARENT.0 as isize) != 0;
   ```
3. Si `capturing` es verdadero, lee las propiedades Win32 de la ventana de escalado:
   - `Magpie.SrcLeft`, `Magpie.SrcTop`, `Magpie.SrcRight`, `Magpie.SrcBottom`
   - `Magpie.DestLeft`, `Magpie.DestTop`, `Magpie.DestRight`, `Magpie.DestBottom`
   - `GetWindowRect(mh)` como `mon`
4. Proyecta `(pt.x, pt.y)` con `visor_core::jp::overlay::map_magpie_cursor(pt, src, dest, mon, true)` ([`visor-core/src/jp/overlay.rs`](../../src-tauri/visor-core/src/jp/overlay.rs#L248-L273)), que replica la fórmula `SrcToScaling` de `Magpie.Core`:
   - Si $v \in [s_{\min}, s_{\max})$:
     $$v_{\text{vis}} = d_{\min} + \text{round}\!\left(\frac{v - s_{\min}}{\max(1,\, s_{\max} - s_{\min} - 1)} \cdot \max(1,\, d_{\max} - d_{\min} - 1)\right)$$
   - Si $v \ge s_{\max}$ o $v < s_{\min}$ y `skip_border == true`: salta al borde del monitor `m_max`/`m_min` manteniendo el desplazamiento.

### 4.4 Cursor software en el overlay (por qué existe `.ov-sw-cursor`)
Cuando Magpie escala, **oculta el cursor del hardware de Windows** y dibuja su propio cursor dentro del *backbuffer* D3D11 (`CursorDrawer::Draw`), **por debajo** de nuestra ventana `reader-overlay` (que es `HWND_TOPMOST`).

Consecuencia: cuando el cursor entra sobre la caja opaca/semiopaca del overlay en modo *click-through* (`want_ct == true`), el cursor dibujado por Magpie **queda tapado por la caja**.

Para resolverlo:
1. Rust envía `softwareCursor: magpie_visible && want_ct`.
2. `Overlay.svelte` activa un cursor SVG vectorial (`.ov-sw-cursor`, `position: fixed`, `z-index: 9999`, `pointer-events: none`, `transform: translate3d(x, y, 0)` con `will-change: transform`) únicamente cuando `softwareCursor && overBox && !toolsHot`.
3. Cuando el cursor está sobre una palabra (`.w[data-i]`), añade la clase `.on-word` para iluminar ligeramente el contorno del puntero.
4. En cuanto el cursor sale de la caja, entra en la barra de herramientas o entra en el popover (donde `want_ct` pasa a `false` y Windows muestra el cursor nativo), el cursor SVG se oculta automáticamente para evitar doble puntero.

Complementariamente, el parche [`02-cursor-dpi-normalize.patch`](../../sidecar/visor-magpie/patches/02-cursor-dpi-normalize.patch) normaliza en `CursorDrawer::_ResolveCursor` los cursores personalizados/animados sobredimensionados (p. ej. `.ani` de 128×128) usando `GetDpiForWindow` y `GetSystemMetricsForDpi(SM_CXCURSOR / SM_CYCURSOR)`, reescalando tamaño y `hotSpot` y forzando filtrado bilineal si `downscaled == true`.

### 4.5 Área real escalada (`destRect`) para novelas 4:3 en pantallas 16:9
La caja de diálogo se guarda en `NovelPrefs.overlay` (`OverlayRect`) como **porcentajes (`0..100`) relativos al área real del juego**, nunca al monitor completo.

El rectángulo físico efectivo `(game_area, monitor)` sigue este flujo:
1. En `Magpie.Core`, `ScalingWindow::_UpdateWindowProps()` invoca `_options.onDestRectChanged(destRect, _rendererRect)` (añadido por `03-overlay-exempt-and-rect.patch`).
2. `main.cpp` llama a `EmitRect(destRect, rendererRect)` por Named Pipe (`SidecarEvent::Rect`).
3. [`src-tauri/src/magpie.rs`](../../src-tauri/src/magpie.rs#L975-L991) guarda `(d, mon)` en `SidecarState::scaled_rect` y emite `magpie-rect`.
4. `active_scaled_rect()` ([`magpie.rs`](../../src-tauri/src/magpie.rs#L317-L326)) devuelve:
   - primero `SidecarState::scaled_rect` si `scaling_state == "scaling"`;
   - si no, respaldo directo leyendo `Magpie.DestLeft/Top/Right/Bottom` y `GetWindowRect` en `imp::read_magpie_window_rect()`.
5. `imp::detect_layout(pids)` ([`overlay.rs`](../../src-tauri/src/reader/overlay.rs#L766-L804)) prioriza:
   1. `crate::magpie::active_scaled_rect()` (exacto para VNs 4:3 escaladas con pilares negros en 16:9/4K).
   2. Área cliente de la ventana del juego (`GetClientRect` + `ClientToScreen`).
   3. Monitor de la ventana en primer plano o monitor principal.

Con estos datos, `visor_core::jp::overlay::game_area_in_monitor_logical(monitor, game_area, dpi_scale)` entrega `gameLogical` al frontend, donde `boxStyle` posiciona la caja con:
```css
left:   gameLogical.x + (gameLogical.w * ovRect.x) / 100
top:    gameLogical.y + (gameLogical.h * ovRect.y) / 100
width:  (gameLogical.w * ovRect.w) / 100
height: (gameLogical.h * ovRect.h) / 100
```
Y la escala de tipografía/controles se adapta automáticamente con `computeOverlayUiScale(gameLogical.h) = clamp(gameLogical.h / 900, 1.0, 2.4)`.

---

## 5. Puente de mando (`Visor-Lectura-JP`)

En [`src-tauri/src/pad.rs`](../../src-tauri/src/pad.rs#L1131-L1153), mientras `reader::overlay::is_visible()` sea `true` y ni la ventana propia ni el menú rápido tengan foco:
- Descuenta las combinaciones reservadas de captura, audio y menú (`mask`, `audio_mask`, `menu_mask`).
- Pasa `newly` y `reader::overlay::is_panel_open()` a `visor_core::jp::overlay::map_overlay_pad_action()`.
- Emite `reader-overlay-pad` hacia `reader-overlay` (con pulso háptico `rumble_tick` en `"anki"` y `"known"`).

| Contexto | Mapeo |
|---|---|
| Siempre activo | `RB` → `hoverToggle`, `←/→` → `wordPrev`/`wordNext`, `↑` → `translate`, `↓` → `explain`, `R3` → `drawerToggle`, `L3` → `boxToggle` |
| Solo con `panel_open = true` | `B` → `close`, `X` → `anki`, `Y` → `known`, `A` → `advanceClose`, `LB`/`LT` → `scrollUp`/`scrollDown` |

En el frontend, `handlePadAction()` activa `couchMode = true` (escala de texto mayor y pistas de botones). Al abrir el diccionario con mando sin palabra previa, `pickFirstNewWord()` elige la primera palabra con definición que no esté en `known`.
