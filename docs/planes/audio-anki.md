# Sistema nuevo de audio automático para minado en Anki

Sustituye por completo el sistema antiguo de grabación manual (`F9` empezar/parar + heurística Biquad centro/timbre + WAV sin comprimir + voz sintética forzada por defecto) por un **búfer circular retroactivo + verificación neural fonética (Silero VAD v5 + SenseVoice-Small + Lindera)**.

## Decisiones cerradas con el usuario

1. **Música de fondo (BGM):** no hace falta aislar la voz en acapella; lo importante es que se escuche bien la frase sin fallos ni líos. Se guarda el audio natural del juego recortado con precisión neural y normalizado en MP3 (128 kbps mono, 100 % compatible con Anki Desktop, AnkiDroid y AnkiMobile iOS).
2. **Frases no dobladas (pensamientos, narración, silencio):** **sin audio por defecto**. Nunca se cuela música ni la frase anterior. En el modal de Anki quedan dos salidas opcionales a 1 clic: **«Rescatar del búfer»** (forma de onda interactiva con tiradores) y **«Voz sintética»** (TTS bajo demanda).
3. **Flujo 100 % automático:** se elimina por completo la grabación manual (botón Grabar/Parar y atajo `record_hotkey`). Al abrir el modal de Anki (en navegador o en el overlay de 1 pantalla) el audio ya se extrae solo del búfer retroactivo.

## Arquitectura

### 1. Captura retroactiva silenciosa (`src-tauri/src/audio/ring.rs`)
- Arranca automáticamente en `novel::on_launch` y se cierra en `novel::on_exit`.
- Usa **WASAPI Process Loopback** sobre el proceso del juego (con respaldo al dispositivo de salida por defecto) a `44 100 Hz` estéreo 16 bits.
- **Búfer circular en RAM de 180 s** (~31 MB RAM, < 0,2 % CPU, 0 % GPU, 0 escritura en disco durante la lectura).
- Mantiene un reloj monotónico de fotogramas sincronizado con `Instant` (rellenando huecos de silencio cuando el juego no emite paquetes).
- **Línea temporal exacta de LunaHook (`novel.rs`):** guarda `first_frame` (instante del *primer* carácter recibido antes del debounce `SETTLE` de 250 ms), `settled_frame` y `end_frame` (cuando llega la siguiente línea).

### 2. Motor neural local bajo demanda (`src-tauri/src/audio/engine.rs` + `pkg.rs`)
- Sin Python, sin engordar el instalador y sin conflictos de DLL: usa **`sherpa-onnx` v1.13.8** (`sherpa-onnx-c-api.dll` + su `onnxruntime.dll`) cargado dinámicamente con `libloading` (mismo patrón que `texthook/luna.rs`), descargado una sola vez en `<config>/audio-engine/` con verificación y extracción atómica (mismo patrón que `framegen/optiscaler.rs`):
  - Runtime Windows x64 (`~7,2 MB`): `sherpa-onnx-v1.13.8-win-x64-shared-MT-Release-no-tts-lib.tar.bz2`
  - VAD (`~2,2 MB`): `silero_vad_v5.onnx`
  - ASR japonés con marcas por token y eventos acústicos (`~158 MB`): `sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2025-09-09.tar.bz2`
- Al cerrar la novela (`novel::on_exit`), los handles se liberan y la memoria vuelve a cero.

### 3. Cerebro de decisión fonética en `visor-core` (`src-tauri/visor-core/src/audio.rs`)
Lógica pura y probada con tests unitarios:
- **Normalización fonética a moras (hiragana)** usando `visor_core::jp::Tokenizer` (Lindera): convierte kanji y katakana a hiragana puro, eliminando signos (`「」『』…―、。！？`), para comparar lo que dijo el actor contra `line[N].text`, `line[N-1].text` y `line[N+1].text`.
- **Protección contra frases sin doblar y colas de la frase anterior:**
  - Sin segmentos VAD en la ventana de la línea → `Unvoiced (NoSpeech)`.
  - Si un tramo de voz empezó antes de `t_first(N) - 0,45 s` y coincide fonéticamente mejor con `line[N-1]` que con `line[N]` → **descartado** (cola heredada de la frase anterior).
  - Si un tramo de voz mezcla la cola de `line[N-1]` y el inicio de `line[N]` sin pausa entre medias → el alineamiento local de tokens de SenseVoice recorta exactamente desde el primer token de `line[N]`.
  - Si el sonido es BGM/canción/SFX que no casa con `line[N]` → `Unvoiced (MismatchOrBgm)`.
  - Si el jugador repitió la voz en la novela (2 repeticiones en la misma ventana) → se elige la toma única más limpia y completa, nunca pegadas las dos.
  - **Exclamaciones cortas (≤ 3 moras: `えっ`, `あっ…`, `ふふっ`):** se aceptan si hay un inicio de voz/risa *nuevo* dentro de `[t_first(N) - 0,30 s, t_first(N) + 1,80 s]` sin arrastre desde `N-1`, sin coincidencia con `line[N-1]` y sin etiqueta pura `<|BGM|>`.
- **Espera en vivo si el usuario abre Anki a mitad de frase:** si es la última línea y aún hay voz activa en la cola del búfer, espera suavemente a que termine (+450 ms de silencio, máx. 8 s) y actualiza el modal en vivo.
- **Postprocesado y codificación:** recorte con márgenes (`90 ms` antes, `200 ms` después), fundidos de `15 ms`, normalización de volumen segura (pico -1,5 dBFS, ganancia máxima +14 dB) y exportación a **MP3 mono 128 kbps** (o WAV de respaldo si hiciera falta).

### 4. Interfaz en `AnkiModal`, `Reader`, `Overlay` y `Ajustes`
- **Arreglo en `Overlay.svelte`:** corregir los mensajes rotos `ankiSend` → `anki` y unificar el flujo con `Reader.svelte`.
- **`AnkiModal.svelte`:**
  - Muestra estado en vivo (`Buscando voz…` / `Escuchando final…` / `Voz detectada · 94 %` / `Sin voz · frase no doblada`).
  - **Forma de onda interactiva** con la selección resaltada y dos tiradores arrastrables (`Inicio` / `Fin`) para ajustar el recorte o **rescatar del búfer** en frases no detectadas.
  - Si no está doblada, selecciona **`Sin audio`** por defecto; botón opcional de **`Voz sintética`** solo si el usuario lo pulsa.
  - Si falta descargar el motor neural, botón directo en el modal con barra de progreso en vivo.
- **Limpieza:** quitar botón «Grabar» de `Reader.svelte`, pastilla `REC`, `record_hotkey` de `Settings`/`reading.svelte.ts`/`lib.rs` (conservando el campo en `Config` con `#[serde(default)]` para compatibilidad con `config.json` existentes) y añadir la fila **«Audio de frases · motor neural»** en Ajustes › Lectura.

## Fases

1. **Cimientos** — Plan, limpieza de la heurística antigua y lógica pura en `visor-core` (búfer, normalización fonética a moras, alineación y decisión anti-falsos-positivos, normalización de volumen, picos de onda y tests).
2. **Motor neural y captura** — Búfer WASAPI continuo con reloj de fotogramas, gestor de descarga atómica de `sherpa-onnx` v1.13.8 + `silero_vad_v5` + `SenseVoice-Small INT8`, FFI segura con `libloading`, extractor bajo demanda, codificador MP3 y prueba real con audio japonés.
3. **Integración y ajustes** — Conectar línea temporal en `novel.rs`, protocolos HTTP/WS (`/audio/...`, `audioExtract`, `audioTrim`, `audioEngineInstall`), soporte MP3 en `anki.rs`, eliminar `record_hotkey` del registro global y añadir el gestor del motor en Ajustes › Lectura.
4. **Interfaz y verificación** — Rediseñar la sección de audio de `AnkiModal.svelte` con forma de onda interactiva y tiradores de recorte/rescate, limpiar `Reader.svelte`, arreglar e integrar `Overlay.svelte` y pasar todas las pruebas (`cargo test`, `npm run check`, `node --test` y prueba real end-to-end).
