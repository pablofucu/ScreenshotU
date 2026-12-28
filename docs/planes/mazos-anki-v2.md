# Mazos de Anki v2, cola offline y guardado en 1 toque

Rehace el sistema de minado y sincronización con Anki alrededor del nuevo **motor de audio automático retroactivo (AAP)** y el **gráfico de traducción v2 (`TranslationGraph`: Schema v2 · 8 colores · Diseño A)**, eliminando la obligación de tener Anki abierto mientras se lee una novela visual.

## Decisiones cerradas con el usuario

1. **Anki y AnkiDroid como destino de repaso:** se aprovechan FSRS y la sincronización de AnkiWeb para poder repasar desde el móvil y cualquier sitio sin rehacer un SRS propio ni obligar al usuario a abrir aplicaciones manuales.
2. **Estructura de mazos recomendada (FSRS):**
   - Mazo padre **`Japonés`** con dos submazos:
     - **`Japonés::Vocabulario`**: tarjetas de palabra en contexto con **sistema de pistas (*Click Card*, estilo Lapis)** — en el anverso sale la palabra grande y un botón táctil «Ver frase» por si hace falta pista; en el reverso van acepciones, lectura, kanji, captura, audio real y el gráfico v2 en desplegable.
     - **`Japonés::Frases`**: tarjetas de frase completa / gramática — en el anverso la frase (y audio); en el reverso traducción natural, contexto de escena (`scene`), **Mapa visual v2 con arcos** y **Desglose de verbos Diseño A**.
   - **Nunca un mazo por novela:** la novela se registra en etiquetas (`novela::<juego>`, `tipo::vocabulario` / `tipo::frase`, `visor-lectura`).
3. **Cero fricción al leer (cola local + sync silencioso a AnkiWeb):**
   - Mientras lees la novela, **Anki puede estar cerrado**. Cada tarjeta se guarda al instante en la tabla `anki_cards` de `visor.db` congelando en disco la captura, el clip MP3 del búfer retroactivo y el JSON v2 del `TranslationGraph` (o pidiéndolo a la IA en segundo plano si aún no existía).
   - **Volcado automático:** si Anki ya está abierto se vacía en caliente y lanza `sync` con debounce; si estaba cerrado, al **cerrar la novela visual** (o al pulsar «Sincronizar ahora») Visor arranca `anki.exe` minimizado, sube todas las tarjetas pendientes con su media, ejecuta `sync` de AnkiConnect hacia **AnkiWeb** y cierra Anki si lo abrió Visor.
4. **Esquema JSON v2 dentro de la tarjeta:**
   - Nuevo soporte en el tipo de nota propio **`Visor · Japonés`** añadiendo los campos `Escena`, `TipoTarjeta`, `PistaFrase` y **`GraficoJSON`**.
   - La plantilla renderiza offline (móvil AnkiDroid + Desktop, claro/oscuro) los **8 colores oficiales**, bandas, grupos, partículas, omitidos, arcos SVG *kakari-uke* y pestaña de **Verbos Diseño A** a partir de `GraficoJSON` (con fallback HTML si no hay JS).
5. **Controles unificados `X`/`Y` y guardado en 1 toque:**
   - **Traducción Gráfica (`1·Mapa` y `2·Verbos`):** `X` guarda la frase en 1 toque (`Japonés::Frases`), mantener `X` abre el modal de ajuste; `Y` activa el selector de palabras de la frase (`←/→` cambia de palabra viendo su definición, `A`/`X` guarda esa palabra en `Japonés::Vocabulario`). Con ratón: botones **«+ Frase» (`F`)** y **«+ Palabra»** + clic directo en bloques/verbos.
   - **Popover de diccionario (Overlay):** `X` guarda la palabra en 1 toque (mantener `X` abre ajuste), `Y` sigue siendo «Ya la sé».
   - **Cajón lateral y Lector 2 pantallas:** botones directos de 1 clic **«+ Frase»** / **«+ Palabra»** y acceso rápido a **«Ajustar»**.
   - **Modal de ajuste (`AnkiModal`):** nunca se deshabilita si Anki está cerrado y es navegable con mando (`A` guardar, `B` cancelar, `LB/RB` captura, `X` probar audio, `Y` alternar audio).

## Fases

1. **Cimientos y cola (`MAV-1`..`MAV-3`)** — Plan, migración SQLite #31 (`anki_cards`), modelo puro `visor_core::jp::cards`, ajustes de mazos/sync en `Config`, arreglo de `readsync.rs` (`graph`), plantilla Anki v2 con `GraficoJSON` y *Click Card* en `anki_tpl.rs`, y pruebas unitarias en `visor-core`.
2. **Cola y sincronización (`MAV-4`..`MAV-6`)** — Guardado en cola instantáneo con congelado de captura/audio retroactivo y generación asíncrona de `TranslationGraph` (sin descartarlo en `ai.rs`), volcado silencioso a AnkiConnect + `sync` a AnkiWeb al cerrar la novela (`novel::on_exit`) y comandos Tauri de gestión de cola.
3. **Controles y Traducción (`MAV-7`..`MAV-8`)** — Botones y controles `X`/`Y` dentro de `TranslationGraphView.svelte`, `pad.rs` y `hotkey.rs`; guardado 1-toque y modal navegable con mando en `AnkiModal.svelte`, `Overlay.svelte`, `Reader.svelte` y `WordList.svelte`.
4. **Mazos y cierre (`MAV-9`..`MAV-10`)** — Pantalla de Mazos/Cola en Visor (`Phrases.svelte` / `Glossary.svelte`) y sección Anki actualizada en `Settings.svelte`; verificación completa (`cargo test`, `cargo check`, `npm run check`).
