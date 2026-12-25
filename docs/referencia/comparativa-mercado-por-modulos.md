# Comparativa de mercado por módulos — Visor de capturas

Análisis comparativo entre lo que ya integra **Visor de capturas** (revisado sobre el repositorio) y las aplicaciones especializadas de cada categoría, detallando qué funciones **faltan** en cada módulo y un enlace/referencia de **vídeo o demo** por módulo.

> **Nota sobre los vídeos:** En los módulos donde la búsqueda devolvió un enlace directo de YouTube se incluye la URL obtenida; en el resto se indica la consulta exacta de búsqueda en YouTube para no inventar enlaces. Este informe es solo documentación (`docs/referencia/`) y respeta la regla fija del proyecto: **las categorías no se tocan ni se mezclan**.

---

## Mapa rápido de los 15 módulos

| # | Módulo | Rivales de referencia | Nivel actual en Visor |
|---|---|---|---|
| 1 | Capturas, visor y organización | ShareX, Greenshot, Steam Game Recording, Medal.tv, digiKam, Immich | Alto en organización y mando; falta vídeo, edición, HDR y OCR |
| 2 | Biblioteca, lanzador y colecciones | Playnite, LaunchBox, GOG Galaxy, Deku Deals | Alto en UX sofá/Wii U; faltan tiendas externas, HLTB y metadatos vivos |
| 3 | Tiempo de juego, estadísticas y planificación | Exophase, Backloggd, HowLongToBeat, Grouvee, Infinite Backlog | Muy alto en analítica local; falta planificación y presupuestos de horas |
| 4 | Rachas, metas y hábitos | Duolingo, Habitica, Finch, Forest, RescueTime | Alto y original (días libres/velas); faltan modos pausa, micro-meta y ritmo |
| 5 | Logros y notificaciones | Achievement Watcher, RetroAchievements, Playnite SuccessStory | Alto en Steam/emuladores; faltan RA, otras tiendas y captura enlazada |
| 6 | Reescalado de imagen (Magpie) | Magpie, Lossless Scaling (LS1), ReShade, IntegerScaler | Muy alto (`VisorMagpie` integrado); faltan presets por contenido y CRT/ReShade |
| 7 | Frame Generation | Lossless Scaling (LSFG 3.1), OptiScaler, Decky-FG/LSFG-VK | Muy alto (LS + OptiScaler dual); faltan dual-GPU guiado y perfiles por escena |
| 8 | Telemetría, HUD y QuickMenu | MSI Afterburner/RTSS, Intel PresentMon, Special K, MangoHud, Decky | Alto (HUD nativo + ETW/PresentMon); faltan gráficas, cuello CPU/GPU y vatios |
| 9 | Modo partida y optimización | Process Lasso, Razer Cortex, ParkControl, BoosterX | Alto en seguridad; faltan afinidad CPU/X3D, core parking y perfiles energéticos |
| 10 | Motor de mandos y háptica (Nexus) | DSX, Steam Input, reWASD, DS4Windows | Muy alto (DualSense primero); faltan comunidad de perfiles y macros/capas profundas |
| 11 | Partidas guardadas y respaldo | Ludusavi, GameSave Manager, Syncthing, SaveState | Alto (Ludusavi + sync cliente); falta nube externa (Rclone/WebDAV) y P2P |
| 12 | Novelas JP, Texthook, diccionario y Anki | LunaTranslator, GameSentenceMiner, YomiNinja, Yomitan, Ttsu | Muy alto (overlay 1 monitor + mando); faltan OCR integrado y corte de voz auto |
| 13 | Integración Nintendo Switch | nxapi, MTP USB nativo, scripts Wi-Fi | Alto (álbum + USB en curso); faltan vídeos, Wi-Fi local y presencia |
| 14 | Streaming y multi-dispositivo | Apollo/Artemis, Sunshine/Moonlight, Parsec, Steam Remote Play | Alto (Apollo + cliente PC/tablet); faltan coop multiusuario y WAN fácil |
| 15 | Audio, salidas y pantalla | EarTrumpet, SoundSwitch, SteelSeries Sonar, DisplayFusion | Bueno (mezclador + cambio salida/monitor); faltan EQ, reglas de mic y HDR auto |

---

## 1. Capturas de pantalla, visor y organización

**En Visor:** `capture.rs`, `snap.rs`, `importer.rs`, `catalog.rs`, `dates.rs`, `thumbs.rs`, `Shots.svelte`, `Viewer.svelte`, `MoveTo.svelte`.
- Atajo global y combo XInput, `Windows.Graphics.Capture` con fallback a monitor, detección de negro, clasificación por juego (`Sin clasificar`), importación copiando con fecha EXIF, cuadrícula virtualizada y vista por días, favoritas, mover múltiples, huella SHA-256 en catálogo.

**Aplicaciones comparadas:** ShareX, Greenshot, Steam Game Recording, NVIDIA ShadowPlay, Medal.tv, Outplayed, digiKam, Immich.

**Funciones que faltan:**
1. **Grabación de vídeo / replay buffer y clips (Steam Game Recording, ShadowPlay, Medal.tv):** buffer continuo configurable, grabación bajo demanda, recorte rápido a MP4/WebM/GIF y marcadores automáticos en línea de tiempo (logros, fin de partida).
2. **Soporte HDR y formatos modernos (Immich, digiKam, Windows):** lectura y tone-mapping de `.jxr` (Windows HDR/Xbox Game Bar) y `AVIF`/`HEIC` para capturas sin colores lavados.
3. **Capturas con región, ventana elegida y scroll (ShareX, Greenshot):** hoy solo captura la ventana del juego o el monitor entero.
4. **Editor rápido / anotaciones (ShareX, Greenshot, Medal.tv):** recortar, flechas, texto, desenfoque/pixelado de datos sensibles y marca de agua al compartir.
5. **Exportación por lotes para compartir y copiar/subir con enlace (ShareX, Medal.tv):** redimensionado a JPEG 1920 px en lote, destinos en la nube/Discord y subida rápida.
6. **Detección visual de duplicados y apilado (digiKam, Immich):** aprovechar el SHA-256 existente para exactos (ya propuesto en `propuestas-mejoras.md`) y añadir *perceptual hashing* / similitud para ráfagas casi iguales y *stacks*.
7. **Etiquetas, búsqueda por texto en capturas (OCR) y álbumes inteligentes (Immich, digiKam):** tags manuales o automáticos, OCR de diálogos/menús y filtros guardados persistentes.
8. **Bandeja de auto-importación desde Steam, Xbox Game Bar y NVIDIA:** hoy está pendiente en el README; los patrones de fecha ya existen.
9. **Comparador A/B lado a lado y puntuación/estrellas (digiKam):** idea ya maquetada en `docs/maquetas/ideas/comparador-capturas.html`.

**Vídeo / demo de referencia:** [ShareX vs Greenshot comparison tutorial (búsqueda YouTube)](https://vertexaisearch.cloud.google.com/grounding-api-redirect/AUZIYQFdH6w-ZtwuQLE_NJzrdmygU1futhucKaKdtzIk4tTAx2zLul-TYLqWG3FczAmYadFs-HfP7DbV0b5zmcXxgbwrkTfXUkfvNFFknnqoWZQNQzfzZ-gH3AcV3COeHNAz99i9QiM) · [Best screenshot software for Windows (YouTube)](https://vertexaisearch.cloud.google.com/grounding-api-redirect/AUZIYQEpR2JZXFBR_Etzp8FUYbWQ20ZIi6A57XMUfgRJfiQetjr80koTfDa96NdbHWQWWj8MthmW4n4RSyxc_mzUBZ8WEy0rdsD9hBs1XzZkfaBfb9Kw0TILSdAq9KP5iYNvUPBd).

---

## 2. Biblioteca, lanzador, colecciones y metadatos

**En Visor:** `games.rs`, `gamedirs.rs`, `installs.rs`, `sgdb.rs`, `palette.rs`, `sagas.rs`, `launcher.rs`, `Home.svelte`, `Titles.svelte`, `Detail.svelte`, `CollTab.svelte`, `MiListaDual.svelte`, `Search.svelte`.
- Lanzador de `.exe` y emuladores, asistente de carpetas masivas, arte SteamGridDB + caché Steam, acento OKLab automático por juego, «Mi lista» con estados, colecciones por categoría con línea de tiempo, ocultos, búsqueda local.

**Aplicaciones comparadas:** Playnite, LaunchBox (Big Box), GOG Galaxy 2.0, Deku Deals.

**Funciones que faltan:**
1. **Sincronización automática de tiendas (Playnite, GOG Galaxy):** importar biblioteca, instalados y tiempo previo desde Steam (más allá de caché local), Epic, GOG, Xbox/Game Pass, EA, Ubisoft e itch.io sin añadir a mano.
2. **Metadatos ricos automáticos (Playnite, LaunchBox):** sinopsis, género, desarrollador, estudio, año de lanzamiento, notas de crítica, idioma y etiquetas (vía IGDB / Steam Store / VNDB para novelas).
3. **Sistema de filtros combinados y vistas inteligentes (Playnite, LaunchBox):** filtrar por género, año, duración, estado, instalado, con logros, sin portada o con ejecutable roto, y guardar vistas/colecciones dinámicas.
4. **Scripts / ganchos pre y post-lanzamiento por juego (Playnite):** ejecutar comandos PowerShell/Batch propios antes de abrir y al cerrar (más allá del Modo partida integrado).
5. **Revisión de integridad de biblioteca (Playnite):** detector de ejecutables o carpetas borradas/movidas, duplicados y juegos sin arte.
6. **Música de fondo ambiental / trailers por juego (LaunchBox, Playnite + UniPlaySong):** tema opcional al navegar por la ficha, con atenuación automática si hay inactividad.
7. **Wishlist, calendario de lanzamientos y seguimiento de precios (Deku Deals, GG App):** seguir juegos por salir y alertas de ofertas (opcional, fuera de lo ya poseído).
8. **Ecosistema de plugins / temas empaquetables (Playnite):** hoy todo es nativo cerrado al repo.

**Vídeo / demo de referencia:** [Playnite Full Setup Guide for PC games & Emulators (2026)](https://vertexaisearch.cloud.google.com/grounding-api-redirect/AUZIYQF-Ou2r3avxEYKn__LmEbpwAS6B4gZUoQe98iCeN-RmBl9phvzcGwr9zlh2f_6TdWyWaOkjdNXWKq8EZlRPKnITtTCpO-Y8Lm0pKSbKsEXjlZ1-ArI4FTwEcPjAL2rL16-z) · [Playnite Full Customization Guide — PS5 UI (2026)](https://vertexaisearch.cloud.google.com/grounding-api-redirect/AUZIYQEQ7vrm2wumxoVkUzM1vn-O1CH4nINGsZ0vF6mb0fHL9AHQ62bHvl8JCatLvOV2z4Z8gwwTL2sL5tXvBMEKhVw_yaDNGTIR4oNCVLKS5iYWndFZ1EYw34iL4cAYCgmn).

---

## 3. Tiempo de juego, estadísticas y planificación

**En Visor:** `stats.ts`, `Stats.svelte`, `StatsWeek.svelte`, `StatsFin.svelte`, `GameStats.svelte`, `Evo.svelte`, `Year.svelte`, `CatLevel.svelte`, `Dias.svelte`.
- Sesiones reales `[inicio, fin]`, integración de días de Switch, clasificación por periodo, calendario de calor de 26 semanas, evolución por juego, pestañas Semana/Terminados/Panorama/Tu año, comparativas con periodo anterior.

**Aplicaciones comparadas:** HowLongToBeat (HLTB), Backloggd, Grouvee, Infinite Backlog, Stash, Exophase, RescueTime.

**Funciones que faltan:**
1. **Estimaciones HowLongToBeat integradas (HLTB, Playnite plugin):** mostrar *Historia principal*, *Main + Extras* y *Completista* en la ficha, y calcular **«horas restantes estimadas»** comparando con tu tiempo jugado.
2. **Planificador de backlog y presupuesto de tiempo (HLTB «Backlog Budget», Notion/calendarios):** fijar horas semanales o anuales disponibles, priorizar cola *Siguiente*, y estimar en qué mes acabarías cada juego de tu categoría.
3. **Diario de sesiones con notas y valoración (Backloggd, Grouvee):** puntuación (media estrella o 1–10), reseña corta, fecha de inicio/fin múltiple (*replays* / NG+) y notas por sesión («me quedé en el jefe X»).
4. **Selector «¿Qué juego ahora?» (Grouvee):** sugerencia/ruleta dentro de la categoría filtrada por tiempo disponible (ej. *«tengo 45 min»* o *«juego corto < 10 h»*).
5. **Calendario visual de sesiones futuras y lanzamientos (Infinite Backlog, GameTrack):** además del mapa de calor pasado, planificar bloques de juego y fechas de salida esperadas.
6. **Balance de tiempo real frente a inactivo/AFK (RescueTime):** descontar tiempo AFK cuando el juego queda en pausa o sin foco/input del mando durante X minutos.
7. **Resumen anual exportable / compartible como imagen (Backloggd, Steam Replay):** generar tarjeta PNG lista para compartir con lo más jugado y terminados del año.

**Vídeo / demo de referencia:** Buscar en YouTube: `HowLongToBeat Backlog Budget planning guide 2025` / `Backloggd tutorial review diary features`.

---

## 4. Rachas, metas diarias y hábitos

**En Visor:** `readgoals.ts`, `readfmt.ts`, `readrings.svelte.ts`, `Streak.svelte`, `components/racha/*`.
- Sistema propio de rachas por clave de meta (`vn`, `jvn`, `pc`, `switch`) con **semana móvil de 2 días libres cada 7**, deuda pagable con minutos extra (partidas ≥ 10 min), meta diferida al día siguiente, día libre extra oculto cada 15 días, velas visuales y avisos en overlay.

**Aplicaciones comparadas:** Duolingo, Habitica, Finch, Forest, one sec.

**Funciones que faltan:**
1. **Modo «Vacaciones / Posada» explícito (Habitica *Inn*):** pausar la racha manualmente cuando viajas o estás enfermo sin quemar días libres ni romper la cadena.
2. **Micro-meta de mantenimiento (Duolingo):** definir un umbral mínimo opcional (ej. 5 min o 1 repaso) en días malos para mantener el hábito vivo sin la presión de la meta completa.
3. **Metas por días específicos de la semana (Habitica):** ej. solo entre semana o metas más largas en fin de semana en lugar de un único número diario fijo.
4. **Temporizador de sesión / Pomodoro con recompensa visual (Forest):** fijar una sesión de *«voy a leer/jugar 25 min»* desde QuickMenu con aviso suave al terminar (útil para evitar agotamiento o controlar el sueño).
5. **Metas acumulativas semanales o mensuales además de diarias:** ej. *«3 h a la semana»* o *«200.000 caracteres al mes»* en novelas, menos punitivo que el día a día.
6. **Enfoque no punitivo opcional (Finch):** vista «sin deuda / amable» que priorice días totales cumplidos este mes/año y progreso positivo frente a la presión de perder la racha.
7. **Límite suave / pausa consciente para juegos compulsivos (one sec):** aviso opcional antes de abrir otro juego tarde por la noche o tras superar un cupo diario.
8. **Hitos visibles y recompensas/cosméticos (Habitica, Duolingo):** medallas de racha (7, 30, 100, 365 días), estadísticas de cumplimiento por día de la semana y *«¿por qué días fallo más?»*.

**Vídeo / demo de referencia:** Buscar en YouTube: `Habitica vs Finch vs Duolingo streak mechanics explained`.

---

## 5. Logros, rarezas y notificaciones en partida

**En Visor:** `visor-core/src/achievements/*`, `src-tauri/src/achievements.rs`, `achpop.rs`, `AchievementsHub.svelte`, `AchievementsModal.svelte`, `TileAch.svelte`.
- Soporte Steam oficial + emuladores (`GSE/Goldberg`, `RUNE`, `CODEX`, `SkidRow`, `TENOKE`), rareza global de Steam, medallero por rareza, copa de platino, ocultos, progreso (`statMax`), aviso en partida y captura automática al desbloquear.

**Aplicaciones comparadas:** Achievement Watcher (y *Next*), RetroAchievements, Playnite *SuccessStory* / *PlayniteAchievements*, Exophase.

**Funciones que faltan:**
1. **RetroAchievements (SuccessStory, RetroArch):** sincronización con API de RA para ROMs/emuladores retro, sets hardcore vs softcore y retos semanales.
2. **Otras plataformas oficiales (Exophase, SuccessStory):** PlayStation (PSN), Xbox Live, GOG, Epic, RPCS3 (PS3) y ShadPS4.
3. **Enlazar la captura del momento al logro:** hoy se dispara la captura al desbloquear pero no se muestra vinculada dentro del detalle del logro (propuesto como `A1` en `propuestas-mejoras.md`).
4. **Guías rápidas / enlace a búsqueda de logro:** abrir guía/vídeo del logro más fácil que falta desde la ficha o QuickMenu (como Steam Overlay / TrueAchievements).
5. **Clasificación de logros perdibles / dificultad y orden configurable:** filtros por *Conseguidos*, *Faltan*, *Con progreso*, *Secretos*, *Perdibles* y orden por fecha, rareza o nombre.
6. **Temas y sonidos personalizados de notificación por rareza:** hoy el estilo está fijo; Achievement Watcher y Playnite permiten elegir estilo PS5/Xbox/Steam y audio por nivel (especialmente Platino).
7. **Línea de tiempo / historial global entre juegos y gráficas de progreso (Exophase):** logros por mes, racha diaria de logros y puntuación global tipo Gamerscore.

**Vídeo / demo de referencia:** Buscar en YouTube: `Playnite SuccessStory RetroAchievements setup guide 2025` / `Achievement Watcher setup showcase`.

---

## 6. Reescalado de imagen (Magpie / `VisorMagpie`)

**En Visor:** `sidecar/visor-magpie/` (`VisorMagpie.exe` sobre `Magpie.Core` v0.13.0 con carpeta `effects/` completa, IPC por Named Pipe, respaldo a `Magpie.exe` externo, `disable_direct_flip` y exención de HWND para overlay JP).

**Aplicaciones comparadas:** Magpie standalone, Lossless Scaling (LS1/Anime4K), IntegerScaler, ReShade, RetroArch (CRT-Royale).

**Funciones que faltan:**
1. **Modo de escalado y shader por juego (pendiente en `magpie-tablet.md` A3):** perfiles automáticos diferenciando pixel art (`Integer`/xBRZ), 2D/novelas (`CuNNy2`/`Anime4K`), 3D (`FSR`/`NIS`/`SGSR`) y retro (`CRT`).
2. **Cadena visual de efectos configurable y vista previa en vivo:** apilar pasadas (ej. *Restore → Upscale → Sharpen/CAS*) con deslizador de nitidez y comparación antes/después en captura real.
3. **Shaders CRT avanzados equivalentes a CRT-Royale / máscaras calibrables (RetroArch, ReShade):** ajuste fino de scanlines, máscara de fósforo, curvatura y bloom para retro/pixel art.
4. **Inyección de post-procesado estilo ReShade (LUT de color, HDR falso/AutoHDR, debanding, CAS):** hoy Magpie no accede al depth buffer del juego (no puede hacer AO/SMAA con profundidad).
5. **Forzado de ventana sin bordes para juegos antiguos (Borderless Gaming):** utilitario integrado para quitar marcos y centrar juegos que solo admiten ventana con bordes antes de escalar.
6. **Selector rápido / comparación rápida desde QuickMenu:** actualmente cerrado por decisión de diseño en `magpie-sidecar.md`, aunque en apps externas se valora alternar nitidez o perfil al vuelo.

**Vídeo / demo de referencia:** Buscar en YouTube: `Magpie upscaler shaders Anime4K CuNNy CRT demo`.

---

## 7. Generación de fotogramas (Frame Generation)

**En Visor:** `visor-core/src/framegen/*`, `src-tauri/src/fg.rs`, `lossless.rs`, `nvapi.rs`, `hw.rs`.
- Router dual **Lossless Scaling** (`Settings.xml` transaccional, LSFG 3.1 Fixed/Adaptive, Flow Scale, NVAPI DRS limiter sin RTSS) + **OptiScaler** (descarga SHA-256, parcheo `OptiScaler.ini`, manifiesto y desinstalación 1-clic), detección anti-cheat, monitor de salud F1–F7, exclusión con Magpie.

**Aplicaciones comparadas:** Lossless Scaling (LSFG 3.1), OptiScaler, Decky-FG / Decky-LSFG-VK.

**Funciones que faltan:**
1. **Combinación guiada OptiScaler + Lossless Scaling:** hoy se usan por separado; usuarios avanzados usan OptiScaler para upscaling nativo (DLSS/FSR/XeSS) y LSFG encima solo para interpolación.
2. **Asistente dedicado para Dual-GPU offloading (Lossless Scaling):** elegir visualmente la GPU secundaria para calcular LSFG y verificar ancho de banda PCIe / salida de monitor sin tocar ajustes manuales.
3. **Perfiles dinámicos de Flow Scale / multiplicador por juego + benchmark de latencia:** calibración automática de 30 s que mida si la GPU satura (>95 %) y recomiende bajar Flow Scale o pasar de 3× a 2×.
4. **Actualización y prueba de versiones nightly/beta de OptiScaler y plugins (OptiPatcher/Nukem):** canal estable vs experimental con rollback a la versión anterior si un juego falla.
5. **Control de limitador AMD ADLX nativo:** en `frame-gen-y-hud.md` solo está implementado NVAPI DRS para NVIDIA; falta el adaptador AMD (y soporte Intel si aplica).
6. **Detección de artefactos de UI / modo de compatibilidad HUD:** lista comunitaria de parámetros `HUDfix` probados por título para OptiScaler.

**Vídeo / demo de referencia:** [Lossless Scaling LSFG 3.1 / Adaptive FG demo (YouTube)](https://vertexaisearch.cloud.google.com/grounding-api-redirect/AUZIYQEAbVxmLNEJWOlO3dO2IRXNqeMVxAqQlSWTDiwHUUjTVqFWyC3ozD1_UcU_m3iWJ2_je5HACZ-ChW8rrYCqO3fE-6Mf3uOnbTq8tmjomRzBmHqZs6RLWBZ4N6dc8TR9dNl) · [OptiScaler overview & setup (YouTube)](https://vertexaisearch.cloud.google.com/grounding-api-redirect/AUZIYQF_gCtasPAWxWGQmKsm5S4KDyLMeuOFa1EYi2GOUTrrHbk5QpfrJ6bhHNEE4ZCKvgOyPkJCzT_XqPCHclYlLRdIHarFuDW_b2WzeCYef_xl3CV8BZ0uJtPXueRRTTSzp7IY).

---

## 8. Telemetría, HUD nativo y menú sobre el juego (QuickMenu)

**En Visor:** `perf.rs`, `hud.rs`, `quickmenu.rs`, `src/quickmenu/*`.
- Telemetría sin inyección (ETW + fallback PresentMon CLI), FPS base/gen, 1 % bajos, frametime, CPU/GPU/VRAM (DXGI budget) y temp NVIDIA, HUD nativo layered 32bpp click-through (compacto/completo, 4 esquinas, excluido de capturas), QuickMenu modular (tiempo/racha, logros, capturas, audio, mando, rendimiento, volver/salir).

**Aplicaciones comparadas:** MSI Afterburner + RTSS, Intel PresentMon, Special K, MangoHud, Steam Overlay, Xbox Game Bar, Decky Loader QAM.

**Funciones que faltan:**
1. **Gráfica en vivo de frametime y diagnóstico GPU vs CPU bottleneck (PresentMon, MangoHud):** tiempos de espera separados (`GPU Busy` vs `CPU Wait`) para saber al instante si te limita CPU o gráfica.
2. **Consumo en vatios, relojes, temperatura de CPU y sensores extendidos (Afterburner/HWiNFO, MangoHud):** hoy solo hay temperatura GPU vía NVML; faltan TDP/watts, VRAM *allocated* vs *budget*, RPM de ventiladores y sensores AMD/Intel.
3. **Log / informe comparativo de sesión (PresentMon, CapFrameX):** guardar CSV y gráfica de cada partida para comparar ajustes (ej. *«antes vs después de OptiScaler»*).
4. **Editor visual del HUD (RTSS, MangoHud/GOverlay):** elegir exactamente qué métricas mostrar, tamaño de fuente, opacidad y disposición horizontal/vertical.
5. **Control de TDP, relojes, curvas de ventilación y undervolt (Afterburner, PowerTools en Decky):** fuera del alcance actual, pero muy pedido en portátiles/handhelds.
6. **Navegador web / guía / notas rápidas en QuickMenu (Steam Overlay):** consultar una guía de logros o ruta de VN sin salir del juego.
7. **Corrección avanzada de frame pacing y HDR retrofit (Special K):** en el plano nativo sin inyección hay límites, pero falta diagnóstico de micro-tirones por cola de swapchain.

**Vídeo / demo de referencia:** [Intel PresentMon vs overlays comparison (YouTube)](https://vertexaisearch.cloud.google.com/grounding-api-redirect/AUZIYQFUSMPtsGV14WZzN8fqhXlyvbGLtVLUNgBAxKwOStKZeYWZfOxxvQiqGRFZExq0XH7axp7bK-yzoTakWtgj20yVXppd_kWwA-hxl32uAojeckoyMvU-8VEzPNBh8WMa3Ik=) · [Decky Loader QAM features showcase (YouTube)](https://vertexaisearch.cloud.google.com/grounding-api-redirect/AUZIYQGvP8XSVyYcup73G6DpcIn4qAefpT9Xv5Ta-j5Yz1CkTv5LfIoVouWkOLJa5flDFPVgWk2VMAOHrS7muXgCFI0DBnLrte_EVEV4GHu5vhS90xbX7BKUl4AHpqa6BuRvpNsc).

---

## 9. Modo partida y optimización del sistema (Juego primero)

**En Visor:** `visor-core/src/game_mode.rs`, `src-tauri/src/quiet.rs`, `partida.rs`, `preflight.rs`.
- Ventana principal dormida (`TrySuspend`), prioridad baja para la app salvo atajo/mando, detención y reanudación de Wallpaper Engine, subida de prioridad al juego (`ABOVE_NORMAL`), reglas por ejecutable (`Ignore`/`Lower`/`Pause`/`Close`) respetando intocables, reapertura automática al salir, aviso de overlays conflictivos.

**Aplicaciones comparadas:** Process Lasso, Razer Cortex, ParkControl, BoosterX.

**Funciones que faltan:**
1. **Afinidad de CPU y CPU Sets por juego (Process Lasso):** clave en Ryzen multi-CCD / X3D e Intel híbridos (P-cores vs E-cores) para evitar saltos de hilo y micro-stutter.
2. **ProBalance dinámico (Process Lasso):** frenar temporalmente procesos de fondo que suban de CPU inesperadamente durante la partida sin cerrarlos.
3. **Gestión de Core Parking y plan de energía temporal (ParkControl):** cambiar al plan de máximo rendimiento / desaparcar núcleos al lanzar y restaurar el plan equilibrado al salir.
4. **Limpieza automática de Standby Memory / resumen de RAM y VRAM liberada (Razer Cortex):** mostrar exactamente cuántos MB de RAM/VRAM se liberaron al activar el Modo partida y si algún programa no se pudo cerrar.
5. **Pausa temporal de Windows Update, indexación y servicios no críticos (Razer Cortex, BoosterX):** de forma *reversible* solo mientras dura la sesión (nunca *debloat* permanente arriesgado).
6. **Validación medida con `scripts/medir-partida.ps1` integrada en UI:** botón «Medir impacto» para comprobar si el Modo partida mejora de verdad el 1 % low en un juego concreto.

**Vídeo / demo de referencia:** Buscar en YouTube: `Process Lasso vs Razer Cortex vs ParkControl gaming benchmarks`.

---

## 10. Motor de mandos, DualSense y háptica (`VisorNexusEngine`)

**En Visor:** `sidecar/visor-nexus/`, `nexus.rs`, `bt_haptics.rs`, `pad_speaker.rs`, `pad.rs`, `mouse.rs`, `Nexus*` panels.
- Sidecar C# sin WPF sobre DS4Windows Nexus (42+ mandos, salidas Xbox 360 / DS4 / DualSense / Edge), modo Nativo directo con HidHide y detector en 3 capas (DLLs + PCGamingWiki + aprendizaje), Audio Haptics USB y BT, Trigger Lab 2 niveles, barra de luz sincronizada con app/eventos, cambio rápido por touchpad/Mute, batería real, OSK global y perfiles por categoría.

**Aplicaciones comparadas:** DualSenseX (DSX), Steam Input, reWASD, DS4Windows.

**Funciones que faltan:**
1. **Perfiles comunitarios buscables por juego (Steam Input, reWASD):** importar y compartir configuraciones de botones/giroscopio/gatillos directamente por título desde un repositorio online.
2. **Capas Shift / menús radiales virtuales en pantalla (Steam Input, reWASD):** menús circulares con icono para acciones rápidas (atajos de emulador, cámara, lectura, herramientas) usando el stick o touchpad.
3. **Macros avanzadas con retardo, secuencia y repetición/turbo (reWASD):** editor visual de combos, *hold/double-press/release* y curvas de respuesta de stick avanzadas (aunque ya existe `BezierCurveEditor.svelte`, faltan macros multi-paso completas).
4. **Calibración guiada de giroscopio y modo *Flick Stick* (Steam Input):** asistente de *drift* del gyro y configuración dedicada de cámara 360° para shooters.
5. **Agrupación virtual de múltiples dispositivos (reWASD):** combinar un mando + teclado/ratón o dos Joy-Con / dispositivos distintos como una sola entrada.
6. **Biblioteca de presets de Audio Haptics y Trigger Lab compartidos por juego (DSX):** hoy hay presets por género, pero no un catálogo específico ajustado a cada juego popular.

**Vídeo / demo de referencia:** Buscar en YouTube: `Steam Input vs reWASD vs DualSenseX DSX comparison 2025`.

---

## 11. Partidas guardadas, respaldo y sincronización

**En Visor:** `visor-core/src/saves/*`, `src-tauri/src/saves.rs`, `backup.rs`, `client.rs`, `clientsync.svelte.ts`, `Saves.svelte`, `SaveConflictModal.svelte`.
- Índice Ludusavi (archivos + registro HKCU), heurísticas por motor, escáner post-sesión de sugerencias por actividad, copias `.zip` con huella SHA-256 y `copia.json`, copia `Antes` obligatoria al restaurar, notas/fijado, poda, comparación y sync cliente↔host con resolución de conflictos.

**Aplicaciones comparadas:** Ludusavi + Rclone, GameSave Manager, Syncthing, SaveState.

**Funciones que faltan:**
1. **Integración directa con nube externa (Ludusavi + Rclone / WebDAV):** hoy la fase 6 «Nube personal» está aparcada (`ESTADO.md`); falta subir copias cifradas a Google Drive, OneDrive, S3, SFTP o WebDAV.
2. **Sincronización P2P en tiempo real sin PC host encendido (Syncthing):** poder sincronizar directamente entre dos PCs / portátil / Steam Deck sin depender de que el host principal esté encendido.
3. **Estrategia «Sync & Link» opcional (GameSave Manager):** enlaces simbólicos/junctions para juegos que no permiten mover su ruta de guardado.
4. **Copia de seguridad cifrada y protección contra ransomware / verificación periódica (restic/Rclone):** test automático de integridad de `.zip` antiguos y cifrado opcional con contraseña.
5. **Perfiles por ranura / ramas de partida (SaveState):** poder bifurcar un guardado (ej. *«Ruta A»* vs *«Ruta B»* en RPGs/novelas visuales) y volver fácilmente con etiquetas claras.
6. **Contribución / actualización de reglas propias y exportación en formato Ludusavi:** exportar tus detecciones manuales para compartirlas o reutilizarlas en otro equipo.

**Vídeo / demo de referencia:** Buscar en YouTube: `Ludusavi Rclone cloud save backup setup` / `Syncthing game saves PC Steam Deck`.

---

## 12. Novelas japonesas, Texthook, diccionario, IA y Anki

**En Visor:** `texthook/*`, `visor-core/src/jp/*`, `src/reader/*`, `src/hook/*`, `anki.rs`, `ai.rs`, `glossary.rs`, `audio.rs`, `voice.rs`.
- LunaHook integrado, filtrado y puntuación de hilos, tokenización Lindera + furigana, diccionarios `.zip` tipo Yomitan, glosario, IA («Estoy perdido»), grabación manual WASAPI del proceso del juego con recorte de música, voz TTS de respaldo, exportación a AnkiConnect, **overlay de 1 monitor con hover + cajón lateral + perfil de mando `Visor-Lectura-JP`**.

**Aplicaciones comparadas:** LunaTranslator, GameSentenceMiner (GSM), YomiNinja, Yomitan, Ttsu Reader, Jiten.

**Funciones que faltan:**
1. **OCR integrado en tiempo real sobre pantalla (LunaTranslator, YomiNinja, GSM):** indispensable para novelas no hookeables, motores cerrados o juegos en emulador (Switch, PS3, etc.).
2. **Recorte automático continuo de voz y captura de la línea para Anki (GameSentenceMiner):** hoy la grabación WASAPI es *manual* (start/stop sin buffer); GSM recorta automáticamente la línea hablada recién escuchada y adjunta la captura exacta con una sola pulsación.
3. **Soporte completo de diccionarios monolingües, frecuencia, pitch accent y kanji (Yomitan, Jiten):** renderizado rico de acento tonal (*pitch graphs*), listas de frecuencia JPDB/CC100/VN y desglose de kanji similar a Yomitan nativo dentro del overlay.
4. **Métricas de lectura avanzadas (GameSentenceMiner, Ttsu Reader):** caracteres leídos por hora (CPH/CPM), total acumulado por novela, mapa de kanji únicos encontrados/conocidos y predicción de horas para acabar según la longitud real en VNDB/Jiten.
5. **Lectura de novelas web / EPUB / libros (`Ttsu Reader`):** importar texto electrónico y compartir el mismo glosario, palabras conocidas y racha que las novelas visuales.
6. **Traducción automática offline / múltiples motores comparables en vivo (LunaTranslator):** selector rápido de motores locales/remotos lado a lado (DeepL, Sugoi offline, LLM local vía Ollama/OpenAI).
7. **Exportación `.apkg` sin Anki abierto:** ya figura en `propuestas-antigravity.md`, útil para estudiar en móvil sin AnkiConnect corriendo.

**Vídeo / demo de referencia:** Buscar en YouTube: `GameSentenceMiner setup Anki mining visual novel 2025` / `LunaTranslator Yomitan integration demo`.

---

## 13. Integración Nintendo Switch

**En Visor:** `nintendo/*`, `visor-core/src/nintendo/*`, `NintendoImport.svelte`.
- Login OAuth/nxapi + Coral, descarga del álbum (límite 100/30 días de Nintendo) sin duplicados, importación de tiempo de juego diario integrada en estadísticas y «Mi lista», plan e importación MTP por USB en curso (`switch-usb.md`) con normalización de demos y sufijos Switch 2.

**Aplicaciones comparadas:** `nxapi`, MTP USB nativo, utilidades Wi-Fi «Send to Smartphone» automatizadas.

**Funciones que faltan:**
1. **Importación y reproducción de vídeos (`.mp4`) de Switch:** actualmente en la prueba USB se saltaron 73 vídeos; falta biblioteca/reproductor de clips cortos.
2. **Transferencia por Wi-Fi local automatizada (sin cable ni microSD):** emular el receptor QR/HTTP local de la consola para traer tandas al instante.
3. **Presencia de amigos / Discord Rich Presence (`nxapi`):** ver qué juegan tus contactos o publicar automáticamente tu actividad actual de Switch/PC.
4. **Auto-detección de conexión USB de la consola:** avisar o lanzar la importación incremental en un clic al enchufar el cable MTP (hoy exige iniciarlo manualmente).
5. **Caché de arte / fichas para Switch 2 y fusión automática de ediciones:** terminar `CDS-3` y automatizar reglas para DLCs, demos y ediciones *Switch 2 Edition* sin renombrar carpetas.

**Vídeo / demo de referencia:** [How to copy Nintendo Switch screenshots to PC via USB (YouTube)](https://vertexaisearch.cloud.google.com/grounding-api-redirect/AUZIYQF_JtaapZSvIZY-p_T58sGfNjr973emde7c4JzWFVo5fiy33YTXvW--y29AQUxqreEhAWws5eG0CRGDnH80rWc7rBzF4yW5qC0eY6H8khtaixBA4Gbv2Dp8mAZc=)

---

## 14. Streaming, cliente remoto y multi-dispositivo

**En Visor:** `apollo.rs`, `stream.rs`, `stream_touch.rs`, `remote.rs`, `client.rs`, `devices.rs`, `mobile/`.
- Host + cliente PC + tablet Android (Capacitor), emparejamiento con código/billete, Apollo/Artemis con pantalla virtual y táctil, API REST `/api/v1/*`, sincronización de partidas y biblioteca, Tailscale en el plan Multi-PC.

**Aplicaciones comparadas:** Apollo/Artemis, Sunshine/Moonlight, Parsec, Steam Remote Play / Together.

**Funciones que faltan:**
1. **Acceso remoto fuera de casa sin fricción (Parsec, Steam Remote Play):** hoy depende de LAN o Tailscale configurado aparte; faltan diagnósticos guiados y *wake-on-LAN* integrado desde el cliente.
2. **Cooperativo local por internet / multiusuario (Parsec, Steam Remote Play Together):** invitar a un amigo con su propio mando y permisos por ventana/entrada.
3. **Ajuste dinámico adaptativo de bitrate/codec/FPS ante caídas de red (Parsec):** métricas de *packet loss*, latencia de codificación/decodificación y aviso visual en la tablet.
4. **Interfaz táctil y ciclo de vida en tablet completados (en curso en `ESTADO.md`):** terminar verificación real en POCO Pad, ocultar opciones exclusivas de PC y afinar latencia de apertura del QuickMenu.
5. **Streaming de audio bidireccional / micrófono remoto (Parsec, Steam):** enviar el micrófono del cliente/tablet hacia el PC host si juegas en voz (Discord).

**Vídeo / demo de referencia:** [Apollo + Artemis virtual display streaming guide (YouTube)](https://vertexaisearch.cloud.google.com/grounding-api-redirect/AUZIYQHDHj-0dQIgqjKy4-JrQOYdNPO_EVfe_ghJmmYt38Rf-8mvoJvenJOx7P4_nhRSZ1o7zlqK2EomKqEAD7zVi_Jl-cCNbMpzV09dDZqSgAm-8KmsvGItnBopOn8Knil_tw==) · [Sunshine/Moonlight vs Parsec vs Steam Remote Play (YouTube)](https://vertexaisearch.cloud.google.com/grounding-api-redirect/AUZIYQGD0WxwBg7c-PbpnDXHRQfSbCOFquR5-HUqnN1cBJ86spk_I9N7CYedSGBV1gOEJT1g3k05O4SYNrOnpxmcKUWhBYhRGiqej22qH8g-GqwwVQbz-vBtFaNbFM5iEp0p5jg==).

---

## 15. Audio por juego, salidas, pantalla y automatizaciones de entorno

**En Visor:** `mixer.rs`, `outputs.rs`, `display.rs`, `AudioMenu.svelte`, `TileAudio.svelte`.
- Mezclador de volumen por aplicación, silencio de salida y micrófono, cambio de dispositivo predeterminado (`IPolicyConfig` para consola/multimedia/comunicaciones), cambio temporal de monitor principal al lanzar un juego.

**Aplicaciones comparadas:** EarTrumpet, SoundSwitch (7.x), SteelSeries Sonar, DisplayFusion.

**Funciones que faltan:**
1. **Reglas automáticas de audio por juego / perfil de pantalla (SoundSwitch 7.x, DisplayFusion):** al lanzar un juego en la TV cambiar automáticamente salida de audio y micrófono (y restaurar volumen exacto al cerrar).
2. **Enrutamiento individual de cada app a un dispositivo distinto (EarTrumpet):** mandar Discord a auriculares y el juego a la TV/altavoces desde el QuickMenu sin cambiar la salida global.
3. **Sub-mezclas virtuales Game / Chat / Media / Mic + EQ por juego (SteelSeries Sonar):** perfiles de ecualización, compresión nocturna (modo noche para cine/diálogos) y supresión de ruido en micrófono.
4. **Silenciar *todos* los micrófonos y estado visual persistente (SoundSwitch):** evitar que una app concreta mantenga abierto otro micrófono secundario.
5. **Perfiles completos de pantalla al lanzar (DisplayFusion):** cambiar resolución, Hz, **HDR on/off** y distribución multimonitor al abrir/cerrar un juego o al pasar a modo consola.

**Vídeo / demo de referencia:** [EarTrumpet Windows volume mixer overview (YouTube)](https://vertexaisearch.cloud.google.com/grounding-api-redirect/AUZIYQHKjrzI6hKPOMW7xO4SuGQyFputpM3bwwyH3LwosQjDPA9VmlFAGy7Jhu3QOl9uV51bwwyH3LwosQjDPA9VmlFAGy7Y6HXMmiq80rvKBEGuO2EqtM_TSmIe0NczvXV-h3g=).

---

## Priorización sugerida (qué aportaría más valor a Visor)

### Impacto alto · Esfuerzo bajo/medio (Quick wins)
- **Módulo 1 / 5:** Enlazar la captura automática al logro (`A1`) + detectar duplicados exactos por el SHA-256 ya calculado (`A4`).
- **Módulo 3:** Integrar tiempos **HowLongToBeat** + selector «¿Qué juego según mi tiempo libre?».
- **Módulo 4:** Modo **Vacaciones/Posada**, **micro-meta de mantenimiento** y **metas semanales/por día de la semana**.
- **Módulo 15:** Reglas automáticas **audio + volumen + HDR** vinculadas al perfil de monitor/juego.
- **Módulo 8:** Métrica **GPU Busy vs CPU Wait** (ya tienes PresentMon) y exportación CSV por sesión.

### Impacto muy alto · Esfuerzo medio/grande
- **Módulo 1:** Soporte **HDR (`.jxr`/AVIF)**, clips cortos / replay buffer y bandeja de auto-importación (Steam/Xbox/NVIDIA).
- **Módulo 2:** Importación/sincronización desde tiendas externas (Steam Web API, Epic, GOG, Game Pass) y metadatos IGDB/VNDB.
- **Módulo 12:** **OCR en tiempo real** para novelas no hookeables + **buffer automático de audio** para Anki (estilo GameSentenceMiner).
- **Módulo 5:** **RetroAchievements** y soporte **PSN/Xbox/GOG/RPCS3**.
- **Módulo 11:** Respaldo cifrado en nube externa (**Rclone/WebDAV**) para desbloquear la fase 6 de Multi-PC.

### Apuestas avanzadas (diferenciadores de nicho)
- **Módulo 9:** Afinidad CPU / **CPU Sets** (Ryzen X3D / Intel híbrido) y **Core Parking** reversible.
- **Módulo 7:** Asistente **Dual-GPU** para Lossless Scaling + combinación guiada **OptiScaler + LSFG** + limitador AMD ADLX.
- **Módulo 10:** Repositorio comunitario de perfiles DualSense/gyro + menús radiales y macros multi-paso.
- **Módulo 13:** Videos `.mp4` de Switch + importación incremental automática al enchufar USB / Wi-Fi local.
