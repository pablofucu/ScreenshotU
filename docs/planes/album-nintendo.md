# Álbum de Nintendo (rama ÁDN)

Traer solas a la biblioteca las capturas que la Switch 2 sube al álbum de la app Nintendo Switch Online, cada una en la
carpeta de su juego dentro de **Switch** (la categoría no cambia) y con su fecha de captura.

Detalle técnico (endpoints, cabeceras, límites, condiciones de nxapi): [referencia/nintendo-api.md](../referencia/nintendo-api.md),
sección «Álbum de la app Nintendo Switch Online».

## Decisiones

Tomadas el 22-nov con la persona:

- Solo Switch 2. El álbum de la app guarda 30 días y como mucho 100 ficheros, así que hay que sincronizar a menudo.
- Inicio de sesión propio para el álbum (identidad de la app Switch Online, `client_id` `71b963c1b7b6d119`), aparte del
  del tiempo de juego. Las dos cuentas pueden ser la misma, pero los tokens no se comparten.
- Usamos el servicio público nxapi-znca-api (código f y cifrado de Coral). Su autor ya nos dio acceso: hay un
  `client_id` de nxapi-auth para la app.
- Las categorías no se tocan: todo va a `Switch/<juego>/`.

Propuestas en este plan (se confirman con la persona en el chat del 3-dic):

- **D1. Solo imágenes.** La biblioteca solo enseña png/jpg/webp; los vídeos se saltan y se cuentan en el estado
  («3 vídeos no se bajan»).
- **D2. Juego de cada captura** (4-dic). Por orden: el título ya enlazado por su id en `switch_titles`; si no, la ficha o
  carpeta de Switch con el mismo nombre (mismo emparejado que «Importar juegos», con el nombre del álbum y el del
  historial), que se enlaza; si solo coincide el nombre base («… Switch 2 Edition») se usa sin enlazar; si no hay
  ninguna, `Switch/<appName>` y se enlaza.
- **D3. Nombres.** Los del importador: `<Carpeta>_AAAA-MM-DD_HH-MM-SS.jpg` en hora local, y la fecha de captura como fecha
  de modificación. Así `parse_date_from_filename` la lee igual que el resto.
- **D4. Sin duplicados por id.** Se apunta el `id` de cada captura de Nintendo en una tabla nueva; lo ya apuntado no se
  vuelve a bajar aunque se mueva o se borre el fichero (si la persona borra una captura, no reaparece).
- **D5. Ritmo** (4-dic, lo pidió la persona). Una vez al día, solo con «Traer las capturas solas»: el hilo mira cada
  hora si han pasado 24 h desde el último intento (si falla no insiste hasta el día siguiente). Siempre de una en una,
  sin reintentos (salvo `Retry-After`). «Traer ahora» en Ajustes trae cuando se pulsa.

## Cómo encaja en el código

- **visor-core** (`src-tauri/visor-core/src/nintendo/album.rs`, con pruebas):
  - leer la respuesta de `Media/List` ya descifrada (campos opcionales, fechas en s o ms);
  - elegir qué bajar: imágenes no apuntadas y no caducadas;
  - carpeta de destino por `titleId` (vinculación de `switch_titles` o carpeta nueva) y nombre libre;
  - migración nueva al final de `db.rs`: `switch_album(media_id TEXT PRIMARY KEY, nx_id TEXT, captured_ms INTEGER,
    path TEXT, fetched_ms INTEGER)`, con su prueba.
- **App** (`src-tauri/src/nintendo/`):
  - `auth.rs`/`login.rs`: sacar `client_id`, `redirect_uri` y scope a un perfil (historial | álbum) para reutilizar la
    ventana de login y el PKCE. Nuevo secreto `Secret::Album` (session token) y `Secret::AlbumCoral` (token de Coral +
    caducidad + na_id + coral user id).
  - `nxapi.rs`: token de nxapi-auth en memoria, `/config`, `/f`, `/encrypt-request`, `/decrypt-response`; espera de
    `Retry-After` guardada en disco; límites de f (10/h método 1). `User-Agent: VisorCapturas/<versión>
    (+https://github.com/pablofucu/ScreenshotU)`; `X-znca-Client-Version` fijo.
  - `coral.rs`: login en Coral (reutiliza el token guardado mientras no caduque), `Media/List`, 401/403 → borrar token.
  - `album.rs`: descarga (https, tamaño = `contentLength`, `.part` y renombrar), apuntar en `switch_album`, avisar a la
    biblioteca para que reescanee solo esas carpetas.
  - Bucle como `sync.rs`: al abrir + cada hora, solo con el permiso activado.
- **Interfaz** (Ajustes › Nintendo): tarjeta «Álbum de la Switch 2» con el aviso del servicio externo y la casilla
  «Entendido» antes de poder conectar, botón Conectar/Desconectar (desconectar borra todos los tokens), interruptor de
  sincronizar sola, «Traer ahora» y estado (última vez, cuántas, último error). Mando primero, tokens de la guía.

## Pasos

| Paso | Qué | Comprobación |
|---|---|---|
| ÁDN-3 | Perfil de login del álbum (client_id, redirect, scope) y su secreto | `cargo test`; login real en la ventana |
| ÁDN-4 | Cliente de nxapi con nuestro `client_id` | prueba de `/config` real; pruebas de `Retry-After` |
| ÁDN-5 | Login en Coral y guardar su token | login real: `accessToken` y caducidad guardados |
| ÁDN-6 | Aviso del servicio externo y botón de conectar | `npm run check`; repaso con mando |
| ÁDN-7 | `Media/List` y descarga de lo nuevo con su fecha | lista real; ficheros con fecha correcta |
| ÁDN-8 | Carpeta por `titleId` | `cargo test -p visor-core` |
| ÁDN-9 | Al abrir y cada hora, con permiso y límites | registro de la app durante una tarde |
| ÁDN-10 | Pruebas de leer la lista y de no duplicar | `cargo test -p visor-core` |
| ÁDN-11 | Prueba con la Switch 2 real | capturas nuevas aparecen en su juego |
| ÁDN-12 | Estado en Ajustes | repaso en la app |

## Cliente de nxapi-auth

- Cliente «screenshotU», tipo *Personal*, `client_id` `uETrUVduAuvkfDpwYj1X5g` (cuenta de la persona, creado el 3-dic).
- Scope concedido el 3-dic: `ca:gf ca:er ca:dr`. Grant types: client credentials y refresh token.
- Exige autenticación del cliente: la web aún no deja crear client secrets, así que se usa un **shared secret** para
  firmar una client assertion. Lo crea la persona; la app lo pide una vez y lo guarda en el Administrador de
  credenciales, nunca en el repositorio.
- `X-znca-Client-Version`: la `ZNCA_API_COMPATIBILITY_VERSION` de nxapi (`src/api/coral.ts`); cambia con Coral. Si `/f` da `incompatible_client`, se copia la nueva.

## Estado (4-dic)

Hecho y con pruebas: ÁDN-3 a ÁDN-10 y ÁDN-12 (núcleo en `visor-core/src/nintendo/album.rs`; app en
`src-tauri/src/nintendo/{nxapi,coral,album}.rs`; interfaz en `src/lib/album.svelte.ts`, Ajustes › Nintendo).
Probado en real: el token de nxapi-auth con la client assertion y `/config`. Probado en el navegador simulado: el recorrido
de Ajustes. Sin probar en real: el login del álbum, la entrada en Coral, la lista y la descarga (ÁDN-11).

## Pendiente de la persona

- En la app: Ajustes › Nintendo › aceptar el aviso, pegar la clave de nxapi (shared secret), conectar el álbum con la
  cuenta de la Switch 2 y «Traer ahora» (ÁDN-11).
- Completar la ficha del cliente en nxapi-auth (descripción, web, contacto): la ven los usuarios de nxapi-auth.
