# Novelas japonesas en un monitor y tele con mando

Plan del 19-dic-2026. Condensa la página de lectura, el diccionario y el Texthook sobre la propia pantalla del juego para poder jugar novelas de la categoría **Novelas japonesas** (`jvn`) cómodamente tanto en un solo monitor (ratón/teclado) como en la tele del salón con mando, conviviendo con el sidecar `VisorMagpie.exe` y `VisorNexusEngine`.

- **Maqueta elegida:** [docs/maquetas/novelas-un-monitor/propuesta-a-hover.html](../maquetas/novelas-un-monitor/propuesta-a-hover.html) (Propuesta A refinada: caja redimensionable encajada sobre el diálogo + popover por hover + cajón lateral).
- **Regla fija respetada:** la categoría «Novelas japonesas» (`jvn`) y el perfil `Visor-Lectura` del resto de novelas visuales no se tocan ni se mezclan.

## Decisiones cerradas con Pablo

1. **Propuesta A refinada (caja calibrable + hover + cajón):**
   - Una caja de diálogo cristalina se coloca y redimensiona (8 tiradores + arrastre + opacidad + tamaño de letra + candado) para coincidir exactamente con la caja de texto original de cada novela, guardando su geometría en **porcentaje relativo al rectángulo real del juego** (`x, y, w, h` en `NovelPrefs`).
   - En vez de clic, el diccionario salta al **pasar el ratón** por encima de una palabra japonesa (con puente de cursor hacia el popover para pulsar `+ Anki` o `Ya la sé` sin cerrarlo, y opción de *Hover directo* o *Hover + Shift*).
   - El **cajón lateral derecho** (historial, traducción, «Estoy perdido», audio, frase a Anki y `Texthook` integrado) se despliega al acercar el cursor al borde derecho o mediante botón del mando, y se repliega al salir (con botón «Fijar»).
2. **100 % nativo sin Yomitan ni Edge en modo overlay:**
   - En modo overlay todo corre en WebView2 de Tauri apoyado en `visor_core::jp::Dict` (diccionarios `.zip` de Yomitan ya cargados por la app), tokenizador Lindera, IA y AnkiConnect. Edge/Chrome queda reservado al modo de 2 monitores (o si el usuario lo elige explícitamente).
   - El overlay lleva `WDA_EXCLUDEFROMCAPTURE` (capturas locales siempre limpias; visible en streaming como el resto de overlays).
3. **Integración directa con el sidecar `VisorMagpie.exe`:**
   - Al ser sidecar propio controlado por Named Pipe, el overlay corre al mismo nivel de privilegios (sin bloqueo UIPI), activa `disable_direct_flip: true` cuando está en uso, se exime su HWND para que Magpie nunca corte el escalado y usa el rectángulo exacto del área escalada (clave para VNs `4:3` dentro de pantallas `16:9`).
4. **Modo de lectura especial con mando (`Visor-Lectura-JP`) para todas las novelas japonesas:**
   - Se activa automáticamente en cualquier título de la categoría **Novelas japonesas** (`jvn`) que se juegue con mando, manteniendo intacta la memoria muscular del modo ratón actual (`Visor-Lectura`) y aprovechando la cruceta y los botones libres para el overlay de estudio.
   - Al forzar el hover con el mando, **empieza siempre en la primera palabra nueva** de la frase actual (si no hay nuevas, en la primera palabra con definición) y se esconde igual de rápido con un botón o automáticamente al avanzar a la siguiente frase.

## Mapa de controles · `Visor-Lectura-JP`

Conserva la base de `Visor-Lectura` (`sidecar/visor-nexus/VisorNexusEngine/Ipc/NexusEngineHost.cs`), fijando el **botón inferior (`A` en Xbox / `✕` Cruz en PlayStation)** como clic izquierdo y **`LB` / `LT` (`L1` / `L2`)** para scroll, y asignando las funciones de estudio japonés a la cruceta y los botones sin uso:

| Control (Xbox / PlayStation) | Leyendo (reposo) | Con hover de palabra abierto | Con cajón lateral abierto |
|---|---|---|---|
| **Stick izq. / Touchpad** | Ratón libre por todo el juego | Si se mueve, el hover sigue al cursor | Ratón / desplazamiento |
| **`A` / `✕` Cruz (botón inferior)** | **Clic izquierdo** (avanzar diálogo / opciones) | **Clic izquierdo** (avanza y auto-cierra hover) | Clic / confirmar |
| **`B` / `○` Círculo (botón derecho)** | **Clic derecho** (menú / ocultar caja del juego) | **Esconder hover** | **Cerrar cajón** |
| **`LB` / `L1` y `LT` / `L2`** | **Scroll arriba (`WUP`) / Scroll abajo (`WDOWN`)** | Scroll en acepciones largas | **Scroll** en historial y lista de palabras |
| **`RT` / `R2`** | Clic izquierdo alternativo (igual que `Visor-Lectura`) | Clic izquierdo alternativo | — |
| **`X` / `□` Cuadrado (botón izq.)** | `Ctrl` (Skip, igual que `Visor-Lectura`) | **Mandar palabra a Anki** (pulso háptico corto) | Mandar a Anki |
| **`Y` / `△` Triángulo (botón sup.)** | `Espacio` (Avance/Auto, igual que `Visor-Lectura`) | **Marcar «Ya la sé»** (salta a la siguiente nueva) | Filtrar Todas / Solo nuevas |
| **`RB` / `R1`** | **Forzar hover** → abre en la **1.ª palabra nueva** | **Esconder hover** (toggle instantáneo) | **Cerrar cajón** |
| **Cruceta `←` / `→`** | Abre hover directo en la **1.ª palabra nueva** | **Saltar a palabra anterior / siguiente** | Cambiar sección |
| **Cruceta `↑`** | **Espiar / ocultar traducción** (como tecla `T`) | Espiar / ocultar traducción | Subir en lista |
| **Cruceta `↓`** | **Estoy perdido** (explicación IA, como tecla `E`) | Abrir / cerrar «Estoy perdido» | Bajar en lista |
| **`R3` (clic stick der.)** | **Abrir / cerrar cajón lateral** (historial, audio, Texthook) | Desplegar cajón lateral | **Cerrar cajón** |
| **`L3` (clic stick izq.)** | **Ocultar / mostrar caja de texto** (ver CG limpio) | Ocultar todo | — |

**Comportamiento automático:**
- Al llegar una línea nueva desde LunaHook, el popover de palabra y la traducción abierta se ocultan solos.
- Al detectar entrada de mando, el popover y el cajón cambian a pistas de botones del mando y suben un escalón de tamaño para leerse a 3 metros en la tele (según [guia-diseno.md](../guia-diseno.md)); al mover el ratón físico, vuelven a pistas de teclado/ratón.

## Fases de implementación

### Fase 1 — Cimientos y Magpie
- **Preferencias y modo de lectura (`visor-core/src/jp/mod.rs`, `src-tauri/src/novel.rs`, Ajustes):**
  - Nuevo ajuste de modo de lector: `auto` (2 monitores → navegador como ahora; 1 monitor → overlay), `overlay` (siempre sobre el juego, también en tele con 2 monitores) y `browser`.
  - Estructura `OverlayRect` en `NovelPrefs` guardada por juego (`x, y, w, h` en porcentaje `0.0..=100.0`, `opacity`, `fontSize`, `locked`, `hoverMode: direct | shift`).
- **Compatibilidad del sidecar `VisorMagpie` (`sidecar/visor-magpie/`, `visor-core/src/magpie.rs`, `src-tauri/src/magpie.rs`):**
  - Activar `disable_direct_flip: true` en `SidecarStartOptions` cuando el juego activo usa overlay de lectura japonesa.
  - Eximir el HWND de la ventana del overlay de lectura en `VisorMagpie` para que no cancele el escalado al interactuar con botones o al calibrar la caja.
  - Exponer por IPC el rectángulo físico efectivo del área escalada (para anclar la caja en `%` sobre el juego real en VNs `4:3` y `16:9`).
- **Pruebas (`visor-core`):** resolución del modo `auto`/`overlay`/`browser`, cálculo de coordenadas en `%` sobre áreas `4:3` y `16:9` con escala DPI, y serialización retrocompatible de `NovelPrefs`.

### Fase 2 — Overlay y hover
- **Ventana overlay nativa (`src-tauri/src/reader/overlay.rs`, nueva entrada `reader-overlay.html` + `src/reader/Overlay.svelte`):**
  - Ventana WebView2 transparente, sin bordes, `HWND_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`, excluida de capturas locales (`WDA_EXCLUDEFROMCAPTURE`, visible en streaming).
  - **Motor click-through + hover simultáneo en Rust:** en reposo la caja de texto mantiene `WS_EX_TRANSPARENT` para dejar pasar todos los clics al juego; un watcher ligero (`GetCursorPos` solo cuando el cursor entra en el área del overlay) envía coordenadas a la webview para detectar la palabra bajo el cursor con `elementFromPoint`. Al entrar el cursor en el popover, el borde derecho del cajón o en modo calibración, se retira `WS_EX_TRANSPARENT` manteniendo siempre `WS_EX_NOACTIVATE` para poder pulsar `+ Anki`, `Ya la sé` o `Traducir` sin robar foco al juego.
- **Calibración por juego:** 8 tiradores (esquinas y bordes), arrastre libre, sliders de opacidad y letra, botón de bloqueo/desbloqueo y persistencia inmediata por `gameId`.
- **Interfaz de estudio 100 % nativa (sin Yomitan):**
  - Popover nativo alimentado por `visor_core::jp::Dict` (lectura, frecuencia JPDB, acepciones, desglose de kanji, `+ Anki`, `Ya la sé`) con puente de cursor anti-cierre accidental.
  - Cajón lateral derecho por hover en el borde (con opción «Fijar»), historial, traducción tapada, «Estoy perdido», grabación de audio, frase a Anki y `HookPanel` como hoja modal integrada (cediendo foco solo si el usuario escribe texto en un campo y devolviéndolo al juego al cerrar).
  - Todos los estilos con tokens de `src/tokens.css` y `reader.css`, probados en Claro y «Noche ahumada».

### Fase 3 — Mando de lectura JP
- **Perfil `Visor-Lectura-JP` (`visor-core/src/dualsense.rs`, `sidecar/visor-nexus/VisorNexusEngine/Ipc/NexusEngineHost.cs`, `src-tauri/src/nexus.rs`):**
  - Sembrar `Visor-Lectura-JP.xml` copiando `Visor-Lectura` (stick izq. y touchpad como ratón, botón inferior `A`/`✕` = clic izquierdo, `B`/`○` = clic derecho, `LB`/`L1` = `WUP`, `LT`/`L2` = `WDOWN`, `□`/`X` = `Ctrl`, `△`/`Y` = `Espacio`, sin gatillos adaptativos ni Audio Haptics).
  - Seleccionar automáticamente `Visor-Lectura-JP` en `resolve_effective_pad_plan` para cualquier título de la categoría **Novelas japonesas** (`jvn`) cuando se juega con mando (dejando `Visor-Lectura` intacto para novelas visuales no japonesas).
- **Puente de mando al overlay (`src-tauri/src/pad.rs`, `src-tauri/src/novel.rs`):**
  - Leer botones libres (`RB`/`R1`, cruceta `← → ↑ ↓`, `L3`, `R3`) y, solo cuando el hover o el cajón estén visibles, interceptar `X`/`□` (Anki + pulso háptico), `Y`/`△` (Ya la sé + salto a siguiente nueva) y `B`/`○` (cerrar).
  - Función pura de selección de **primera palabra nueva** en la frase actual (con fallback a primera palabra con definición si todas son conocidas) y auto-ocultado al recibir nueva línea de LunaHook.
- **Modo sofá:** escala de tipografía legible a 3 metros y pistas dinámicas mando ↔ ratón según el último dispositivo usado.

### Fase 4 — Integración y pruebas
- **Ciclo de vida en [novel.rs](../../src-tauri/src/novel.rs):** al abrir una novela japonesa, elegir automáticamente overlay vs. Edge según modo y número de monitores; al cerrar el juego, ocultar/destruir el overlay y restaurar el perfil de mando y `VisorMagpie`.
- **Pruebas automáticas:**
  - `cargo test -p visor-core` (resolución de `Visor-Lectura-JP` solo en `jvn`, geometría en `%` sobre `4:3` y `16:9`, selección de 1.ª palabra nueva y salto entre palabras).
  - `npm run check` limpio en frontend.
- **Verificación real en PC y tele:**
  - 1 monitor con ratón (calibrar caja, hover directo / Shift, cajón lateral, captura limpia sin overlay).
  - Tele con `VisorMagpie` y mando (escalado sin cortes al usar hover/Anki/traducción, scroll con `LB`/`LT`, clic con botón inferior `A`/`✕`, salto palabra a palabra con cruceta y auto-ocultado al avanzar frase).
