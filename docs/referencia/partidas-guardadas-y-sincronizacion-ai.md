# Sistema de Partidas Guardadas y Sincronización (Referencia para IA)

Documento técnico autocontenido sobre cómo el visor **descubre**, **respalda**, **restaura**, **sugiere por actividad** y **sincroniza entre PCs** las partidas guardadas.

> **Reglas de oro al tocar este sistema**
> - Los archivos de partida del juego **solo se leen**, salvo al ejecutar una restauración explícita.
> - Toda restauración (`restore`, `restore_one`, `restore_import`) crea primero una copia `CopyKind::Antes` de los destinos que se van a sobrescribir.
> - Las migraciones en `src-tauri/visor-core/src/db.rs` son inmutables (solo añadir nuevas al final).
> - No bloquear ni restaurar partidas mientras el juego objetivo esté abierto (`state.active`).
> - **Finales de línea**: conservar LF/CRLF de cada archivo.
> - **Verificación**: `npm run check` y `cargo test -p visor-core` en verde.

---

## 1. Mapa de archivos

| Capa | Archivo | Responsabilidad |
| --- | --- | --- |
| Core · orquestación y DB | `src-tauri/visor-core/src/saves/mod.rs` | `SaveEnv`, `SaveLoc`, `Detection`, `detect`, `detect_all`, `measure`, `place_name`, CRUD de `save_paths`, wrapper `registry` (`reg.exe`). |
| Core · Ludusavi | `src-tauri/visor-core/src/saves/manifest.rs` | Descarga/parseo de `manifest.yaml` → índice JSON Windows-only, `detect_steam_appid`, `Manifest::find`, `fill` y `resolve`. |
| Core · motores | `src-tauri/visor-core/src/saves/engines.rs` | Reglas heurísticas por motor, Steam `userdata`, carpetas de emuladores Steam, carpetas genéricas `save*` y búsqueda por nombre. |
| Core · comodines | `src-tauri/visor-core/src/saves/glob.rs` | Expansión read-only de `*`, `?`, `**` (`DEEP = 10`) e `inside_or_same`. |
| Core · copias y sync | `src-tauri/visor-core/src/saves/archive.rs` | `.zip` con `copia.json`, `copias.json` (notas/fijado), huella SHA-256, poda, comparación, `plan_import`/`remap`, `restore_import`, máquina de estados `decide_sync`. |
| Core · actividad | `src-tauri/visor-core/src/saves/activity.rs` | Escáner post-sesión de archivos modificados en `[start_ms, end_ms]`, puntuación, colapsado, tablas `save_suggestions` y `save_ignore`. |
| Core · API remota | `src-tauri/visor-core/src/remote.rs` | Endpoints `/api/v1/saves/manifest`, `/api/v1/saves/latest`, `/api/v1/saves/upload` (incluye streaming hasta `512 MB`). |
| Core · config | `src-tauri/visor-core/src/config.rs` | Campos `saves_auto` y `saves_dir`. |
| Backend · comandos host | `src-tauri/src/saves.rs` | Comandos Tauri `saves_*`, `sys_env` (Documentos real + SteamPath), `spawn_auto_manifest_refresh`, `after_session`, `host_latest_zip`, `host_receive_zip_file`. |
| Backend · cliente | `src-tauri/src/client.rs` | Sincronización entre PC cliente y host (`client-save-sync.json`), `sync_game_saves_inner`, `after_local_session`, comandos `client_sync_save*`, `client_local_saves_*`. |
| Backend · cierre juego | `src-tauri/src/launcher.rs` | Dispara `saves::after_session` y (si está emparejado) `client::after_local_session`. |
| Backend · remoto | `src-tauri/src/remote.rs` | Conecta `save_latest`, `save_upload`, `save_upload_file`, `saves_manifest_dir` y reenvía el evento `saves-copied`. |
| Frontend · estado | `src/lib/saves.svelte.ts` | Estado reactivo `sv`, llamadas `saves_*`, acciones/mando, listeners `saves-copied` / `saves-suggested` / `saves-library-scan`. |
| Frontend · cliente | `src/lib/clientsync.svelte.ts` | Estado reactivo `saveSync`, resolución de conflictos en 2 pulsaciones, `syncGameSave`, `pickLocalSaveFolder`. |
| Frontend · pantalla | `src/screens/Saves.svelte` | UI «Explorador» de copias, comparación archivo a archivo y cajón «Dónde guarda». |

---

## 2. Cómo está configurado y qué archivos persisten

### Configuración (`Config` en `config.rs`)
- `saves_auto: bool` (por defecto `true`): copia automáticamente al cerrar el juego si hubo cambios, y también permite la copia inicial al aceptar una sugerencia o en el barrido de biblioteca.
- `saves_dir: String` (por defecto `""`): carpeta raíz personalizada; si está vacía se usa `<config>/partidas` (`state.paths.saves`).

### Estructura en disco
- **Copias por juego**: `<saves_root>/<NombreSaneado> [<ultimos_6_alfanum_del_game_id>]/`
  - Archivos `.zip`: `<YYYY-MM-DD_HHMMSS>-<auto|manual|antes-de-restaurar>[-N].zip`
  - Dentro de cada `.zip`:
    - `copia.json` (`CopyManifest`): `version: 1`, `gameId`, `gameName`, `createdMs`, `kind`, `fingerprint` (SHA-256), `entries` (`[{ path, kind, anchor }]`), `files`, `bytes`.
    - `e<i>/<ruta_relativa>`: archivos de la ubicación `i`, relativos a su `anchor`.
    - `e<i>.reg`: clave exportada del registro de Windows (`reg export ... /y`).
  - `copias.json` (`BTreeMap<filename, { note, pinned }>`): notas y copias fijadas, escritura atómica (`.part` + `rename`).
- **Índice Ludusavi** (en `state.cache_dir`):
  - `ludusavi-index.json`: `Vec<MEntry>` (solo rutas Windows; descarta `<xdg`, `/Library/`, `<home>/.`, y registros que no empiecen por `HKEY_CURRENT_USER`).
  - `ludusavi-meta.json`: `{ etag, fetchedMs, games }`.
- **Estado de sync en PC cliente** (en `state.config_dir`):
  - `client-save-sync.json`: `{ hostId, lastGlobalSyncMs, games: { [gameId]: SaveSyncEntry } }`.
  - Si cambia `hostId` respecto al emparejamiento actual, el almacén se reinicia en memoria/disco al leer.
- **Temporal de sync en cliente**: `<cache_dir>/save-sync/sync-<sha256_16>.zip` (eliminado con `TempFileGuard`).

### Tablas SQLite
1. `save_paths` (en `saves/mod.rs`):
   - `PRIMARY KEY (game_id, path)`
   - Columnas: `game_id`, `path`, `kind` (`'path' | 'registry'`), `manual` (`0|1`), `enabled` (`0|1`).
   - **Solo almacena**:
     - Rutas manuales (`manual = 1`).
     - Rutas detectadas que el usuario desactivó (`manual = 0, enabled = 0`).
     - Reactivar una detectada **borra su fila** (el estado normal no se persiste).
2. `save_suggestions` (en `saves/activity.rs`):
   - `PRIMARY KEY (game_id, path)`
   - Columnas: `game_id`, `path`, `place`, `score`, `reason`, `files`, `size`, `modified_ms`, `detected_ms`, `dismissed`.
3. `save_ignore` (en `saves/activity.rs`):
   - `path PRIMARY KEY`, `created_ms`. Rutas ignoradas globalmente para todos los juegos.

---

## 3. Cómo funciona la búsqueda de partidas guardadas

### 3.1 Entorno de rutas (`SaveEnv`)
En `saves/mod.rs` se parte de variables de entorno (`USERPROFILE`/`HOME`, `APPDATA`, `LOCALAPPDATA`, `PUBLIC`, `PROGRAMDATA`, `WINDIR`, `USERNAME`). En Windows, `src-tauri/src/saves.rs::sys_env()` además resuelve:
- `documents`: mediante `SHGetKnownFolderPath(FOLDERID_Documents)` (respeta OneDrive).
- `steam`: registro `HKCU\Software\Valve\Steam\SteamPath` (solo si el directorio existe).

> **Importante**: `exe_of(game)` solo devuelve ejecutable cuando `source == Source::Manual && launch == Launch::Exe { exe }`. Los juegos emulados o de solo capturas **no** tienen ejecutable para autodetección; solo aplican rutas manuales (o coincidencia por nombre si se invoca `detect`).

### 3.2 Orden de fuentes en `detect` / `detect_all`
- `detect(...)`: **solo devuelve** ubicaciones detectadas que existen actualmente en disco/registro (+ todas las manuales aunque no existan).
- `detect_all(...)`: incluye **también** ubicaciones detectadas que aún no existen. Es imprescindible para `here_locs` al mapear e importar partidas en un PC donde el juego aún no se ha abierto.

Fuentes en orden:
1. **Ludusavi (`Origin::Ludusavi`)** — `manifest.rs`:
   - Fuente: `https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml` (~18 MB, filtrado a Windows e indexado en JSON).
   - Se refresca en segundo plano 20 s tras arrancar la app si no existe índice o si han pasado ≥ 7 días (`MANIFEST_AUTO_REFRESH_MS`), usando `If-None-Match` / `ETag`. No descarga nada si hay un juego activo.
   - Orden de emparejamiento en `Manifest::find(name, exe)`:
     1. **ID de Steam** (`detect_steam_appid(exe)`): busca hasta 4 directorios ancestros:
        - `steam_appid.txt` o `steam_settings/steam_appid.txt`
        - INIs de emuladores Steam: `steam_emu.ini`, `tenoke.ini` (acepta clave `id`), `rune.ini`, `codex.ini`, `flt.ini`, `ali213.ini`, `smartsteamemu.ini`, `cream_api.ini`, `steam_api.ini`, `steam_api64.ini`, `valve.ini`
        - `steamapps/appmanifest_*.acf` (si el juego está dentro de `steamapps/common/<dir>`)
     2. **Nombre de carpeta de instalación** (ancestro más cercano; si hay colisión, desempata por `base_by_launch` o nombre normalizado).
     3. **Ejecutable relativo** (`launch`), ignorando nombres genéricos (`GENERIC_EXES`: `game.exe`, `launcher.exe`, `nw.exe`, etc.) si no coincide también el nombre.
     4. **Nombre normalizado del juego** (`norm_key`).
   - Marcadores resueltos en `fill()`: `<base>`, `<root>` (Steam si contiene `<root>/userdata`, si no padre de `<base>`), `<game>`, `<home>`, `<winAppData>`, `<winLocalAppDataLow>`, `<winLocalAppData>`, `<winDocuments>`, `<winPublic>`, `<winProgramData>`, `<winDir>`, `<osUserName>`, `<storeUserId>` (`*`), `<storeGameId>` (`steam_id` o `*`). Si tras sustituir queda algún `<`, se descarta la ruta.
   - Registro: solo `HKEY_CURRENT_USER` y sin comodines ni `<`.

2. **Reglas por motor (`Origin::Engine`)** — `engines.rs`:
   - Motores soportados: **Ren'Py** (lee `config.save_directory` en `game/options.rpy` o busca en `%APPDATA%\RenPy`), **RPG Maker MV/MZ/2000/2003/XP/VX/VX Ace**, **Wolf RPG Editor**, **KiriKiri**, **BGI / Ethornell**, **Artemis Engine**, **CatSystem2**, **SiglusEngine**, **ONScripter**, **YU-RIS**, **AdvHD**, **GameMaker**, **Unity** (`*_Data/app.info` → `LocalLow/<company>/<product>` + registro HKCU; o `UnityPlayer.dll` + búsqueda anidada en `LocalLow`), **Unreal Engine** (localiza `Engine/` + `<Proyecto>/Binaries`), **Godot**, **NW.js**, **Electron**.
   - **AppID Steam extra**: si `detect_steam_appid(exe)` encuentra un ID, añade `<steam>/userdata/*/<appid>/remote` y comprueba 7 raíces de emuladores (`GSE Saves`, `Goldberg SteamEmu Saves`, `Public/Documents/Steam/RUNE`, `CODEX`, `EMPRESS`, `SmartSteamEmu`, `AppData/Steam/CODEX`).
   - **Carpetas con nombre de partidas junto al juego** (profundidad 1–2): `save`, `saves`, `savedata`, `save_data`, `savegame`, `savegames`, `saved games`, `userdata_save`.
   - **Búsqueda por nombre** en 6 raíces de Windows (`LocalLow`, `Local`, `Roaming`, `My Games`, `Documents`, `Saved Games`), profundidad 2 (1 en `My Games`), ignorando `SKIP_TOP_DIRS`, `GENERIC_KEYS` y carpetas vacías.

3. **Rutas manuales (`Origin::Manual`)**: filas con `manual = 1` en `save_paths`.

### 3.3 Deduplicación y medición
- `detect_inner` descarta duplicados (por `path_key`: minúsculas, `/` y sin barra final).
- Si una ubicación **sin comodines** ya contiene el `literal_prefix` de otra (o la nueva contiene a una anterior), gana la **carpeta más externa**.
- Límites de seguridad en `measure` / `glob`:
  - `MATCH_CAP = 2_000` coincidencias por patrón.
  - `MEASURE_CAP = 50_000` archivos medidos por ubicación.
  - `DEEP = 10` niveles máximos para `**`.
- Las claves de registro se comprueban con `reg query` (`CREATE_NO_WINDOW`) y no miden bytes ni archivos.

### 3.4 Detector automático por actividad de sesión (`activity.rs`)
Se ejecuta:
- Al cerrar un juego de PC en `saves::after_session` **solo si** no había ubicaciones detectadas, o si con `saves_auto = true` no hubo cambios en las ubicaciones conocidas durante esa partida.
- Manualmente con `saves_scan_last_session` (revisa hasta las últimas 3 sesiones en la tabla `sessions`).
- En barrido retroactivo de biblioteca `saves_scan_library` (y automáticamente 20 s tras el arranque).

Algoritmo `scan_session`:
1. Ventana: `[start_ms - 2_000, end_ms + 5_000]`.
2. Raíces escaneadas (`ROOT_ENTRY_CAP = 25_000` entradas por raíz, `follow_links = false`, archivos `1 B ..= 100 MB`):
   - **Alta señal**: `LocalLow`, `Saved Games`, `My Games`, `Steam/userdata` (`min_rel_depth = 2`), carpeta del juego.
   - **Señal normal**: `AppData/Roaming`, `AppData/Local`, `Documents` (salta `My Games`), `Public/Documents`.
3. Excluye `SKIP_TOP_DIRS`, `SKIP_DIR_SEGMENTS` (cachés, logs, crashes, etc.), `SKIP_EXTS`, rutas ya conocidas e ignoradas (`save_suggestions.dismissed = 1` + `save_ignore`).
4. **Colapsa** carpetas hijas dentro de un ancestro también activo.
5. **Puntuación** (`MIN_SCORE = 30`, máximo `MAX_SUGGESTIONS = 5`):
   - Base: `+20` («Modificado en partida»)
   - Coincide con tokens del juego/exe/carpeta: `+45`
   - Token de carpeta de partidas (`save`, `savedata`, `slot`, `profile`, `remote`, etc.): `+25`
   - Contiene al menos un archivo con extensión típica (`SAVE_EXTS` o sin extensión): `+15`
   - Raíz de alta señal: `+15`
   - `mod_files >= 2` o `total_size <= 5 MB`: `+10`
   - Penalización si NO es alta señal NI coincide nombre NI nombre de carpeta de partidas: `-35`
6. Aceptar una sugerencia (`suggestion_accept`) la inserta como manual activa en `save_paths`, la borra de `save_suggestions` y, si `saves_auto = true`, crea la primera copia al momento.

---

## 4. Copias `.zip`, huella, comparación y remapeo entre PCs

### Huella (`fingerprint`)
SHA-256 calculado sobre los ítems ordenados por `zip_name`:
- Para archivos: `zip_name` + `size` (`u64` LE) + `mtime_ms` (`i64` LE).
- Para claves de registro (`e<i>.reg`): `zip_name` + `size` (`u64` LE) + **contenido completo** del `.reg`.

Con `skip_if_same: true`, no se crea un `.zip` nuevo si la copia más reciente en `dir` tiene la misma huella.

### Rotación / poda (`prune`)
- `KEEP_AUTO = 10`: conserva las 10 copias `CopyKind::Auto` **no fijadas** más recientes.
- **Nunca** poda copias `Manual`, `Antes`, ni las que tengan `pinned: true` en `copias.json`.

### Comparación (`compare`)
- Compara cada entrada del `.zip` con su archivo actual (ruta `anchor + safe_rel(rest)`):
  - Tamaño + comparación byte a byte (buffer 64 KB) → `same` | `changed` | `onlyCopy`.
  - Archivos presentes ahora en las ubicaciones pero ausentes en el `.zip` → `newNow`.
  - Registro: exporta la clave actual a `.tmp-comparar-*` y compara contenido byte a byte.
- La precisión de fechas en `.zip` es de ~2 s; por eso tanto `plan_import` como `decide_sync` usan un **margen de `2000 ms`**.

### Remapeo entre PCs (`plan_import` / `remap` / `restore_import`)
Cuando se importa (o sincroniza) un `.zip` hecho en otro equipo:
1. Para cada entrada `CopyEntry` de la copia:
   - `Registry`: solo se mapea si la clave normalizada (`reg_key`) existe también en `here`.
   - `Path`: busca en `here` (sin repetir destino, usando `used: HashSet`) la ubicación con mayor puntuación por `common_tail(parts(src), parts(dest))`:
     - Exacta o ≥ 2 componentes finales en común: válida (`n * 10 + exacto`).
     - Solo 1 componente final en común: válida **únicamente** si el último componente NO está en `GENERIC_TAIL_DIRS` (`save`, `saves`, `savedata`, `config`, `data`, `remote`, etc.).
     - Patrón con comodín (ej. `Save*.rvdata2`): si coincide el último componente del patrón (`pattern_tail`), también casa (puntuación `1`).
2. `is_likely_dir(p)`: para destinos que aún no existen, evita tratar carpetas con punto (`Game v1.2`) como archivo (si tiene espacio, o no tiene extensión alfanumérica de 1–8 chars, o es solo dígitos → carpeta).
3. `restore_import` aborta si **ninguna** ubicación casa (`!anchors.iter().any(Option::is_some)`).
4. Valida `safe_rel` y que cada `anchor` destino sea ruta absoluta antes de escribir.
5. `local_newer = newest_copy > 0 && newest_local > newest_copy + 2000` (solo comparando archivos que efectivamente se sobrescribirían).

---

## 5. Sincronización unificada entre PCs (Cliente ↔ Host)

### 5.1 API HTTP del Host (`visor-core/src/remote.rs`)

| Método y ruta | Auth | Query / Cabeceras | Comportamiento |
| --- | --- | --- | --- |
| `GET /api/v1/saves/manifest` | Solo `caller.kind == "pc"` | `If-None-Match` | Sirve `ludusavi-index.json` (o `304`). Envía `ETag` y `X-Visor-Manifest-Games`. |
| `GET /api/v1/saves/latest` | Dispositivo emparejado | `id` (req), `meta=1\|true` | Llama a `host_latest_zip` (crea copia `Auto` al vuelo si hubo cambios locales en el host). Con `meta=1` devuelve JSON `{ createdMs, files, fingerprint }`. Sin `meta`, devuelve el `.zip`. Cabeceras: `X-Visor-Save-Created`, `X-Visor-Save-Files`, `X-Visor-Save-Fingerprint`. `404` si no hay copia; `409` si el juego está abierto en el host. |
| `POST /api/v1/saves/upload` | Solo PC emparejado | `id` (req), `restore` (default `true`), `force` (default `false`) | Streaming a archivo temporal (tope `MAX_SAVE_UPLOAD = 512 MB`). Llama a `host_receive_zip_file`. Si `restore && !force && local_newer && can_map` → devuelve `{ saved: false, restored: false, hostNewer: true, ... }` **sin archivar el `.zip`** (evita duplicados y no envenena `host_latest_zip`). Deduplica por huella SHA-256. Si el juego está abierto en el host, guarda copia pero devuelve `gameRunning: true, restored: false`. Si restaura, llama `restore_import` (con copia `Antes`), emite `saves-copied` y hace `bump_changes()`. |

### 5.2 Flujo en el PC cliente (`client.rs::sync_game_saves_inner`)
1. Bloquea si el juego está abierto en el cliente (`state.active`).
2. Asegura el índice Ludusavi local (`ensure_client_manifest` → descarga de `/api/v1/saves/manifest` si falta).
3. Calcula `local_save_stats` (con `detect`) y `here` (con `detect_all`).
4. Consulta metadatos ligeros del host (`fetch_save_latest_meta`). Si falla la red, marca `pending` (y `dirty = true` si ya lo estaba o si el disparador es `AfterSession`).
5. **Camino rápido `OnConnect`**: si `!entry.dirty && host_exists && local_exists && entry.status != "conflict" && entry.status != "pending"` y coincide la huella (o `host_created_ms == entry.host_created_ms && local_newest_base <= host_created_ms + 2000`), marca `up_to_date` sin bajar el `.zip`.
6. Si hay copia en el host (y no se fuerza `host_newer` ni es `AfterSession` sin copia previa), descarga el `.zip` y ejecuta `plan_import(&tmp_zip, &here)` para obtener `newest_copy_ms`, `newest_local_ms` y `host_fp`.
7. Llama a `archive::decide_sync(SyncStateInput)` (o fuerza `Pull`/`Push` si el usuario confirmó la resolución de un conflicto).
8. Actualiza `client-save-sync.json` de forma atómica bajo `SAVE_SYNC_LOCK` y emite el evento `client-save-sync`.

### 5.3 Tabla de decisión de `decide_sync` (`SLACK_MS = 2000`)

| Trigger | Condición | Acción |
| --- | --- | --- |
| Cualquiera | `!host && !local` | `Noop` |
| Cualquiera | `same_fingerprint` | `MarkSynced` |
| Cualquiera | `host && !local` | `Pull` |
| Cualquiera | `!host && local` | `Push` si `local_dirty`, `AfterSession` o `Manual`; si no `Noop` |
| `AfterSession` | `host_newer` / resto | `ConflictHostNewer` / `Push` |
| `OnDownload` | `local_dirty` | `ConflictHostNewer` si `host_newer`, si no `Push` |
| `OnDownload` | `!local_dirty` | `ConflictLocalNewer` si `local_newer`, si no `Pull` |
| `OnConnect` | `local_dirty` | `ConflictHostNewer` si `host_changed && host_newer`, si no `Push` |
| `OnConnect` | `!local_dirty` | `Pull` si `host_newer` o `host_changed`; `ConflictLocalNewer` si `local_newer`; si no `MarkSynced` |
| `Manual` | `local_dirty` | `ConflictHostNewer` si `host_newer`, si no `Push` |
| `Manual` | `!local_dirty` | `Pull` si `host_newer`; `Push` si `local_newer`; si no `MarkSynced` |

> **Nota sobre conflictos**: en la UI (`clientsync.svelte.ts`), un conflicto arma una confirmación de 6 segundos (`saveSync.confirmId`). Pulsar «Sincronizar» por segunda vez llama a `client_sync_save(id, force: true)`, que sobrescribe en la dirección indicada (`local_newer` → `Pull`, `host_newer` → `Push`), guardando siempre antes una copia `Antes`.

---

## 6. Comandos Tauri y eventos

### Comandos (`saves.rs`)
- `saves_info(id)` → `SavesInfo`
- `saves_set_enabled(id, path, kind, enabled)`
- `saves_add(id, path)` / `saves_remove(id, path)`
- `saves_accept_suggestion(id, path)` / `saves_dismiss_suggestion(id, path, global)`
- `saves_scan_last_session(id)` / `saves_scan_library(backup_missing)`
- `saves_backup(id)` / `saves_restore(id, file)` / `saves_restore_file(id, file, entry)`
- `saves_import_preview(id, file)` / `saves_import(id, file)` (rechaza rutas UNC y no-`.zip`)
- `saves_set_note(id, file, note)` / `saves_set_pinned(id, file, pinned)`
- `saves_delete_copy(id, file)` / `saves_export_copy(id, file, dest)` / `saves_copy_files(id, file)` / `saves_open_dir(id)`
- `saves_status()` / `saves_update_manifest()`

### Comandos de sincronización cliente (`client.rs`)
- `client_sync_save(id, force?)`
- `client_sync_all_saves()`
- `client_save_sync_status()`
- `client_local_saves_info(id)` / `client_local_saves_add(id, path)` / `client_local_saves_remove(id, path)`

### Eventos emitidos al frontend
- `saves-copied`: `{ id, name, message, error }` (copia automática al cerrar o recepción desde otro PC).
- `saves-suggested`: `{ id, name, count, topPlace }`.
- `saves-library-scan`: `{ gamesChecked, gamesDetected, newlyBackedUp, gamesWithSuggestions, totalSuggestions }`.
- `client-save-sync`: snapshot completo de `SaveSyncStore` cada vez que cambia.

---

## 7. Cosas a tener en cuenta / posibles trampas para una IA

1. **`detect` vs `detect_all`**: usa `detect` para mostrar/medir/crear copias; usa **`detect_all`** (`here_locs`) para importar o sincronizar desde otro PC (porque el juego puede no haberse abierto aún en el destino).
2. **Emuladores**: `exe_of` devuelve `None` para cualquier juego con `source != Source::Manual`. No se autodetectan por motor ni Ludusavi a menos que se cambie esa política explícitamente.
3. **Resolución de juegos en el host durante sync**: `resolve_game_for_sync` busca primero en `state.games` y luego en `crate::installs::resolve_game` (necesario para juegos emparejados con IDs distintos).
4. **No duplicar archivos en `host_receive_zip_file`**: los conflictos sin `force` deben retornar `saved: false` antes de mover el temporal a `dir`; de lo contrario, la copia conflictiva se convertiría en la «más reciente» de `host_latest_zip`.
5. **Reconstrucción segura de rutas**: `copy_of` canonicaliza rutas y bloquea `..` (`ParentDir`); `restore_some` exige `safe_rel` y `anchor` absoluto; `valid_import_zip` bloquea rutas UNC (`\\` / `//`).
6. **Subida de `.zip` entre discos**: `move_file_into` hace `fs::rename` y, si falla (p. ej. distinto volumen), cae a `fs::copy` + `fs::remove_file`.
7. **Precision de timestamps en `.zip`**: `zip::DateTime` trunca a ~2 s y usa hora local. No bajar `SLACK_MS` (`2000 ms`) ni quitar la tolerancia en `plan_import`.
8. **No bloquear el cierre de la partida**: `after_session` y `after_local_session` siempre corren en un `std::thread::spawn` aparte.
9. **Pruebas unitarias clave**:
   - `saves::tests` (nombres legibles, deduplicación, `detect_all`)
   - `saves::manifest::tests` (índice Windows, `find`, `fill`, `detect_steam_appid`; incluye test `#[ignore] real_manifest`)
   - `saves::engines::tests` (Ren'Py, RPG Maker, Unity, Unreal, GameMaker, VNs, emuladores Steam, búsqueda por nombre)
   - `saves::glob::tests`
   - `saves::archive::tests` (ciclo completo, remapeo entre PCs, `GENERIC_TAIL_DIRS`, `decide_sync`)
   - `saves::activity::tests` (filtrado de ruido, puntuación, aceptación/descarte global)
   - `tests/savesync.test.ts` (pruebas TS del lado frontend)
