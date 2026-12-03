# Propuestas de mejora y funciones nuevas (revisión del 3-dic-2026)

Pensadas para quien usa el visor cada día desde el sofá con el mando. No repiten `docs/propuestas-mejoras.md` (A1–A8, B1–B7, C1–C9) ni lo aparcado (comparador A/B, salvapantallas, .apkg, ritmo de lectura, colecciones C1, nube personal, álbum de Nintendo). Cuando una propuesta refuerza una de esas, se cita.

**Regla de `CLAUDE.md`:** ninguna toca las categorías. Todo vive dentro de una categoría, y las listas o paneles nuevos van agrupados por categoría sin mezclar títulos.

Esfuerzo: S = menos de un día · M = de 1 a 3 días · L = más de 3 días. Las líneas citadas son orientativas: busca por el nombre.

Formato de cada propuesta: **Título**. Qué hace · Por qué sirve · Esfuerzo · Qué toca · Backend nuevo.

---

## 1. Inicio

### Mejoras de lo que ya hay

**I1. Repaso de frases en la ficha de metas.**
- **Qué:** al arrancar sale un aviso «Tienes N frases para repasar (Ajustes › Lectura)» (`controller.svelte.ts:2996-3003`) que dura unos segundos. La propuesta es que la ficha de metas de Inicio (`ReadCard.svelte`) muestre, en la meta de novelas japonesas, una línea «12 frases por repasar» que con A abra el repaso de todas: `openPhrases(null, '', true)`, en `phrases.svelte.ts:81`.
- **Por qué:** el SRS solo funciona si se hace a diario, y hoy el repaso está escondido en Ajustes.
- **Esfuerzo:** S.
- **Toca:** `ReadCard.svelte`, `Home.svelte` (foco `read`) y `phrases_due_count`, que ya llega también a la tablet (`remote/core.ts:22`).
- **Backend nuevo:** no.

**I2. «Dónde lo dejaste» en Seguir jugando.**
- **Qué:** al enfocar una tarjeta de `RecentCard`, enseñar la última captura de la última partida (cruzar `t.plays.at(-1)` con `t.shots` mediante `shotInRange`, `stats.ts:476`) y el texto «Última partida: ayer, 1 h 20».
- **Por qué:** al volver a un juego tras días sin tocarlo, la última imagen recuerda dónde estabas mejor que el hero.
- **Esfuerzo:** S.
- **Toca:** `RecentCard.svelte` (hoy usa el hero o `shots[0]`, l.12-21) y `Home.svelte` (`meta()`, l.68).
- **Backend nuevo:** no.

### Funciones nuevas

**I3. Recuerdos: «Tal día como hoy».**
- **Qué:** las capturas hechas en este mismo día de años anteriores, con una fila por categoría (nunca mezcladas). Con A se abre el visor con esa lista, igual que una colección o el Álbum (`albumSnap`).
- **Por qué:** con 14.000 capturas, es la forma de que vuelvan a verse sin buscarlas.
- **Esfuerzo:** S–M.
- **Toca:** un derivado nuevo en `store.svelte.ts` sobre `shots[].date`, un componente `Recuerdos.svelte` y el visor con lista.
- **Backend nuevo:** no.
- **Duda:** si va en Inicio, depende de H1, todavía sin confirmar. Si no, va en el Álbum de cada categoría.

**I4. Hoja de fin de partida.**
- **Qué:** hoy, al cerrar el juego, solo sale el aviso «Has jugado 1 h 20 a …» (`controller.svelte.ts:2358-2363`). La propuesta es una hoja con:
  - el tiempo de la partida;
  - las capturas hechas;
  - los logros desbloqueados (`unlocks_between`, ya existe para la semana);
  - cómo queda la meta del día y la racha de esa categoría.

  Desde la hoja se lanza el repaso de A5.
- **Por qué:** es el momento de cerrar la partida. Refuerza A5 (repaso al terminar) y le da un sitio.
- **Esfuerzo:** M.
- **Toca:** `controller.svelte.ts` (evento `game-exited`, `app.gain`), `readgoals.ts`, `week_achievements` y una hoja nueva.
- **Backend nuevo:** no.

---

## 2. Biblioteca y visor

### Mejoras de lo que ya hay

**B1. Contexto de la captura en el visor.**
- **Qué:** con Y (Detalles), además de la fecha y la resolución (`Viewer.svelte:108-110`), mostrar algo como «Partida del 3 dic · minuto 42 de 1 h 50 · hora 37 del juego», calculado con `t.plays`. Si hay un logro en esos segundos, añadir su nombre, como en A1.
- **Por qué:** sitúa la imagen en la historia del juego sin ningún dato nuevo.
- **Esfuerzo:** S.
- **Toca:** `Viewer.svelte` y una función pura `shotContext(t, s)` en `stats.ts`, con su prueba.
- **Backend nuevo:** no.

**B2. Búsqueda sin tildes, por iniciales y por palabras sueltas.**
- **Qué:** `titleMatches` (`store.svelte.ts:94`) hace un `includes` literal. La propuesta es normalizar (NFD sin diacríticos y sin puntuación) y aceptar:
  - palabras en cualquier orden;
  - iniciales: «ffx», «ff7»;
  - con números romanos y arábigos equivalentes.
- **Por qué:** con el teclado en pantalla, cada letra cuesta. «pokemon» tiene que encontrar «Pokémon».
- **Esfuerzo:** S.
- **Toca:** `store.svelte.ts:94`, que usan el buscador global y el Catálogo, más una prueba en `tests/`.
- **Backend nuevo:** no.

**B3. Ráfagas plegadas en la cuadrícula.**
- **Qué:** las capturas del mismo juego hechas a menos de N segundos entre sí se muestran como una pila «×6». A la despliega, y el visor las recorre normalmente.
- **Por qué:** las ráfagas llenan filas enteras y obligan a pasar de largo con el mando. Complementa A4 (repetidas), que solo encuentra copias exactas.
- **Esfuerzo:** M.
- **Toca:** `shotlayout.ts`, `Shots.svelte` y `Thumb.svelte`.
- **Backend nuevo:** no.

**B4. La ficha del juego con Partidas y Frases a la vista.**
- **Qué:** dos píldoras más en `.dchips` (`Detail.svelte:157-202`):
  - «Partidas: copia de hace 2 días», con `savesSummary`, `saves.svelte.ts:186`;
  - en las categorías de lectura, «Frases: 12 por repasar», con `phrases_due_count(gameId)`.

  Hoy las dos cosas solo se alcanzan desde Start.
- **Por qué:** la ficha es la pantalla por la que se pasa antes de jugar, y es donde importa saber si la partida está a salvo.
- **Esfuerzo:** S.
- **Toca:** `Detail.svelte` (foco y pistas) y `controller.svelte.ts` (`data-act`).
- **Backend nuevo:** no.

### Funciones nuevas

**B5. Usar una captura como fondo o portada del juego.**
- **Qué:** desde el visor, Start › «Usar como fondo de la ficha» (recorte 1920×620) o «Usar como portada» (recorte 2:3), con encuadre por stick. Se guarda en Grafismos como hace «Del PC» del selector de SteamGridDB.
- **Por qué:** muchas novelas y juegos de Switch no tienen arte en SteamGridDB, y la mejor imagen suele ser una captura propia.
- **Esfuerzo:** M.
- **Toca:** `ActionMenu.svelte` (un `MenuItem` nuevo), `sgdb.svelte.ts` y un comando de recorte que reutilice `visor-core/src/thumbs.rs`.
- **Backend nuevo:** sí, pequeño.

**B6. Poner una captura de fondo de escritorio.**
- **Qué:** Start › «Poner de fondo de escritorio», solo en el PC.
- **Por qué:** es lo que se hace a mano con las favoritas.
- **Esfuerzo:** S.
- **Toca:** `ActionMenu.svelte` y un comando `set_wallpaper` (`SystemParametersInfoW`), excluido en `remote_call.rs`.
- **Backend nuevo:** sí, pequeño.

**B7. Clasificar en lote los juegos sin estado.**
- **Qué:** dentro de una categoría, desde el menú Start de la lista, recorrer uno a uno los juegos sin estado que tienen tiempo o capturas:
  - A: Jugando;
  - X: Pendiente;
  - Y: Terminado, que abre la fecha y la nota;
  - LB: Abandonado;
  - B: saltar.

  Incluye los «olvidados»: con horas y sin jugarse desde hace meses.
- **Por qué:** Mi lista, Terminados y las estadísticas dependen del estado, y ponerlo juego a juego desde la ficha es lento.
- **Esfuerzo:** S–M.
- **Toca:** `StatusBar.svelte`, `milista.svelte.ts` y `ActionMenu.svelte`. Los datos `status` y `statusMs` ya existen.
- **Backend nuevo:** no.

**B8. Marcas en capturas: «Spoiler».**
- **Qué:** marcar una captura como spoiler. Las marcadas salen difuminadas en el Álbum, Recuerdos, las capturas al azar de las colecciones, Inicio y la tablet, y se ven con A.
- **Por qué:** en las novelas visuales, las mejores capturas suelen ser del final.
- **Esfuerzo:** M.
- **Toca:** el mismo patrón que las favoritas (`set_favorite`, `app.favs`), más `Thumb.svelte` y `collections.ts:221`.
- **Backend nuevo:** sí. Una tabla nueva requiere una migración nueva al final de `db.rs`, con su prueba.

---

## 3. Estadísticas

### Mejoras de lo que ya hay

**E1. Cuánto tardaste en terminarlo.**
- **Qué:** en Terminados y en la ficha de un juego terminado, mostrar algo como «Terminado en 23 días · 31 h · 18 sesiones» (de `firstPlayed` a `finishedMs`, más `sessions`), y la mediana por categoría.
- **Por qué:** es el dato que se mira al terminar algo y hoy no sale en ninguna parte.
- **Esfuerzo:** S.
- **Toca:** `stats.ts` (`finishedYear`, l.628: añadir `firstPlayed` y `sessions` a `FinRef`), `StatsFin.svelte` y `Detail.svelte:172`.
- **Backend nuevo:** no.

**E2. Notas en Terminados.**
- **Qué:** el reparto de notas de 1 a 5 de cada categoría y «Los mejor valorados del año».
- **Por qué:** la nota ya se pide al terminar y nadie la vuelve a ver.
- **Esfuerzo:** S.
- **Toca:** `stats.ts` y `StatsFin.svelte`, con el dato `Title.rating`.
- **Backend nuevo:** no.

**E3. Frente al mismo periodo del año anterior.**
- **Qué:** en el nivel Categoría, junto a las cifras del periodo, «+4 h frente a nov 2025». Hoy `CatLevel.svelte` no compara con nada.
- **Por qué:** dice si se juega o se lee más o menos que antes, sin tener que ir a Tu año.
- **Esfuerzo:** S.
- **Toca:** `stats.ts` (`catPeriod` y `catSummary` con el rango desplazado un año) y `CatLevel.svelte`.
- **Backend nuevo:** no.

### Funciones nuevas

**E4. Tu mes.**
- **Qué:** un resumen mensual con las mismas tarjetas que Tu año (`Year.svelte`) y por categoría. El día 1 sale el aviso, igual que «Tu semana» (`WeekNew`).
- **Por qué:** el año queda lejos y la semana es corta. Un mes es justo el plazo en que se termina un juego.
- **Esfuerzo:** M.
- **Toca:** `stats.ts` (generalizar `yearReview` a un rango), `Year.svelte` y `weeknew.svelte.ts`.
- **Backend nuevo:** no.

**E5. El montón de pendientes de cada categoría.**
- **Qué:** un chip con:
  - cuántos pendientes hay;
  - cuánto tiempo llevan esperando de media (`statusMs`);
  - cuántos entraron y salieron este año;
  - «Al ritmo de este año, lo vacías en 14 meses».
- **Por qué:** pone cifras a la lista de pendientes y da motivo para empezar uno o descartarlo.
- **Esfuerzo:** S–M.
- **Toca:** una función pura en `stats.ts` con su prueba, y el chip en Panorama o en el nivel Categoría.
- **Backend nuevo:** no.

**E6. Duración estimada (HowLongToBeat).**
- **Qué:**
  - en la ficha y en Pendiente: «Historia ~25 h · Completo ~60 h»;
  - en Terminados: tu tiempo frente a esa estimación.
- **Por qué:** sirve para elegir qué empezar según el tiempo que se tenga.
- **Esfuerzo:** M–L.
- **Toca:** una caché en la base, más `Detail.svelte` y `milista.svelte.ts`.
- **Backend nuevo:** sí: cliente HTTP y una migración nueva.
- **Riesgo:** la API no es oficial y cambia.

---

## 4. Rachas y lectura

### Mejoras de lo que ya hay

**R1. Aviso de racha en peligro.**
- **Qué:** a una hora configurable (por ejemplo, las 21:00), si una categoría con racha activa no tiene la meta cumplida y no hay día libre que la cubra, sale una notificación de Windows (ya se usan para el emparejamiento) y un aviso en la tablet.
- **Por qué:** la racha se pierde por despiste, no por falta de ganas.
- **Esfuerzo:** S–M.
- **Toca:** `readgoals.ts` (estado del día), un temporizador en Rust con la notificación existente y Ajustes › Metas.
- **Backend nuevo:** sí, poco.
- **Relación:** es distinto de R6 del plan de resumen semanal, que es la notificación del lunes.

**R2. Velocidad de lectura mes a mes.**
- **Qué:** una gráfica de caracteres por hora de cada mes y de palabras conocidas nuevas de cada semana. Los datos ya llegan en `ReadStats.days` y `ReadStats.weeks`.
- **Por qué:** es la prueba de que el japonés mejora, y eso motiva más que la racha.
- **Esfuerzo:** S–M.
- **Toca:** `reader/Stats.svelte` y la pantalla de racha de la meta de novelas japonesas (`Streak.svelte`), con `readstats_get`, que ya está en la tablet.
- **Backend nuevo:** no.
- **Relación:** es distinto del «ritmo de lectura» aparcado (`archivo/propuestas-antigravity.md` §3.4), que estima cuándo se termina una novela.

### Funciones nuevas

**R3. Comprensión estimada por novela.**
- **Qué:** el porcentaje de palabras de lo leído que ya están entre tus palabras conocidas, por sesión y por novela, por ejemplo «Esta novela: del 82 % al 88 %».
- **Por qué:** mide lo que importa al aprender y ayuda a elegir la siguiente novela.
- **Esfuerzo:** M.
- **Toca:** el registro de líneas del lector (`src-tauri/src/novel*` y `readstats`) y `reader/Stats.svelte`.
- **Backend nuevo:** sí: contar los tokens conocidos al guardar cada línea. Si hace falta una columna, migración nueva.

---

## 5. Mi lista y colecciones

### Mejoras de lo que ya hay

**L1. Al terminar, el siguiente.**
- **Qué:** después de guardar «Terminado» en `StatusBar.svelte`, proponer el primer Pendiente de la misma categoría (por `listPos`), con «Empezar ahora», que lo pasa a Jugando y lo lanza, o «Luego».
- **Por qué:** cierra el ciclo de la lista en el momento en que hay ganas de empezar algo.
- **Esfuerzo:** S.
- **Toca:** `StatusBar.svelte` y `milista.svelte.ts` (`buildBoard`, l.139).
- **Backend nuevo:** no.

**L2. Próximamente.**
- **Qué:** los Pendiente con fecha de salida en el futuro van a una subfranja «Próximamente» con cuenta atrás. El día que salen, aviso en Inicio: «Hoy sale X».
- **Por qué:** la fecha de lanzamiento ya se guarda y SteamGridDB la rellena sola, pero no sirve para nada en la lista.
- **Esfuerzo:** S.
- **Toca:** `milista.svelte.ts` (`buildBoard`, que hoy no mira `release`), más `WeekNew` o un aviso parecido.
- **Backend nuevo:** no.

**L3. Más órdenes para Pendiente.**
- **Qué:** además del orden manual, ordenar por fecha de salida, por cuándo se añadió (`statusMs`) o, con E6, por duración.
- **Por qué:** con muchos pendientes, el orden manual se queda viejo.
- **Esfuerzo:** S.
- **Toca:** `milista.svelte.ts`, `ActionMenu.svelte` y una clave nueva en la configuración.
- **Backend nuevo:** no.

### Funciones nuevas

**L4. Elegir por mí.**
- **Qué:** en Mi lista, Start › «Elegir por mí». Una ruleta corta entre los Pendiente (o los Jugando) de la categoría abierta, con más peso para los que llevan más tiempo esperando. A juega y B tira otra vez.
- **Por qué:** acaba con la indecisión del sofá en diez segundos.
- **Esfuerzo:** S.
- **Toca:** `milista.svelte.ts`, `ActionMenu.svelte` y `controller.svelte.ts`. Hay sonido y vibración ya hechos.
- **Backend nuevo:** no.

**L5. Colecciones automáticas por categoría.**
- **Qué:** estanterías de solo lectura al final de Colecciones, generadas con los datos:
  - «Más de 50 h»;
  - «Con un 5»;
  - «Abandonados con capturas»;
  - «Salieron en los 90»;
  - «Aún sin capturas».
- **Por qué:** dan vida a la pestaña sin tener que crear nada a mano.
- **Esfuerzo:** M.
- **Toca:** `collections.ts` (`collItems`), `CollTab.svelte` y `store.svelte.ts` (`collShelves`, l.536).
- **Backend nuevo:** no.
- **Nota:** C1 está aparcado porque falta elegir la vista; esto es contenido y vale con cualquier vista.

**L6. Reseña de una línea al terminar.**
- **Qué:** además de la nota de 1 a 5, una frase opcional («Final flojo, música de 10») escrita con el teclado en pantalla. Se ve en Terminados y en la ficha.
- **Por qué:** dentro de un año, la nota sola no recuerda por qué.
- **Esfuerzo:** M.
- **Toca:** `StatusBar.svelte`, `types.ts` (`Title.review`) y `StatsFin.svelte`.
- **Backend nuevo:** sí: columna nueva mediante una migración nueva con su prueba. La 7 no se toca.

---

## 6. Logros

### Mejoras de lo que ya hay

**G1. Cerca del 100 %.**
- **Qué:** en la vitrina, dentro de cada categoría, un orden o filtro con los juegos que tienen un 75 % o más y lo que les falta («faltan 3»). El porcentaje ya se calcula (`AchievementsHub.svelte:62-68`).
- **Por qué:** dice qué juego merece una última partida.
- **Esfuerzo:** S.
- **Toca:** `AchievementsHub.svelte` (pestaña o filtro dentro de `games`).
- **Backend nuevo:** no.

**G2. Logro objetivo fijado.**
- **Qué:** en el detalle de un logro, «Fijar como objetivo». El menú del juego (`TileAch`) lo enseña en lugar del `nextTarget` automático.
- **Por qué:** el siguiente logro automático no siempre es el que se persigue.
- **Esfuerzo:** S–M.
- **Toca:** `AchievementsModal.svelte`, `TileAch.svelte` y una clave nueva en la configuración, `achTarget: Record<gameId, apiName>`.
- **Backend nuevo:** no, basta `patchConfig`.

**Refuerzo:** A1 (la captura del logro) sigue siendo la mejora más barata de esta área.

### Funciones nuevas

**G3. Hitos del visor por categoría.**
- **Qué:** medallas propias calculadas con datos locales, por ejemplo:
  - 100 capturas de un juego;
  - 50 h en una novela;
  - 30 días de racha leyendo;
  - 10 terminados de Switch en un año;
  - un año desde la primera captura.

  Van en una pestaña más de la vitrina, agrupadas por categoría, y la fecha se deduce de los datos.
- **Por qué:** muchas categorías (Switch, novelas, emuladores) no tienen logros de Steam.
- **Esfuerzo:** M.
- **Toca:** `src/lib/hitos.ts`, puro y con pruebas, y `AchievementsHub.svelte` (`achHubTab`). Los «vistos» se guardan como en `weeknew.svelte.ts`.
- **Backend nuevo:** no.

---

## 7. Partidas guardadas

### Mejoras de lo que ya hay

**P1. Copia de la partida desde el menú del juego.**
- **Qué:** una acción «Copiar partida ahora», que se puede fijar, en el menú sobre el juego. Usa `backupNow` (`saves.svelte.ts:390`).
- **Por qué:** se piensa en la copia justo antes del jefe, con el juego delante, no al cerrarlo.
- **Esfuerzo:** S–M.
- **Toca:** `QuickMenu.svelte`, una baldosa o una acción en `TileTime` y `TileBack`, y `quickmenu/data.ts`.
- **Backend nuevo:** probablemente no; el comando ya existe.

**P2. Juegos sin copia.**
- **Qué:** en el menú Start de la lista, «Revisar partidas de la categoría»: los juegos lanzables cuyas partidas no se localizan o que no tienen copia en 30 días, con la acción «Dónde guarda…» (LB en `Saves`).
- **Por qué:** una partida sin copia solo se descubre cuando ya se ha perdido.
- **Esfuerzo:** S–M.
- **Toca:** `saves.svelte.ts` y una hoja nueva.
- **Backend nuevo:** sí, un comando agregado `saves_status_all(platform)`.
- **Relación:** es el mismo patrón que A7, la revisión de la biblioteca.

### Funciones nuevas

**P3. Nombre para las copias fijadas.**
- **Qué:** al fijar una copia, ponerle un rótulo corto, elegido de una lista («Antes del jefe», «Capítulo 3», «Final») o escrito con el teclado en pantalla.
- **Por qué:** entre veinte copias con fecha, no se sabe cuál restaurar.
- **Esfuerzo:** M.
- **Toca:** `Saves.svelte` y `saves.svelte.ts` (`togglePin`, l.436).
- **Backend nuevo:** sí, un metadato de la copia.

---

## 8. Menú sobre el juego

### Mejoras de lo que ya hay

**Q1. Favorita desde «Capturas de la sesión».**
- **Qué:** `TileShots` permite borrar con Y y deshacer (`TileShots.svelte:141-156`), pero no marcar favoritas. La propuesta es que X marque la captura enfocada como favorita.
- **Por qué:** se elige justo después de hacer la captura, sin salir del juego.
- **Esfuerzo:** S.
- **Toca:** `TileShots.svelte` y `QuickMenu.svelte`, con `set_favorite`, que ya existe.
- **Backend nuevo:** no.

### Funciones nuevas

**Q2. Temporizador de descanso y hora de dormir.**
- **Qué:** en `TileTime`:
  - «Avísame en 30, 60 o 90 min» o «a las 00:30»: al llegar, aviso sobre el juego y vibración;
  - «Suspender el PC al cerrar el juego», con `suspendPc`, que ya existe en `TopBar`.
- **Por qué:** en el sofá se pierde la noción del tiempo, y apagar el PC desde el sofá es incómodo.
- **Esfuerzo:** S–M.
- **Toca:** `TileTime.svelte` y `quickmenu.rs`, por el canal de `goalNotice`.
- **Backend nuevo:** sí: un temporizador en Rust para que funcione con el menú cerrado.

**Q3. La frase actual con diccionario en el menú (novelas japonesas).**
- **Qué:** una baldosa «Lectura» con la última línea del hook. La cruceta recorre las palabras, A abre la definición, X la manda a Anki e Y muestra la traducción.
- **Por qué:** desde la tele no está el monitor del lector, que se abre a la izquierda del juego (`reader/mod.rs`, `monitor`).
- **Esfuerzo:** L.
- **Toca:** una baldosa nueva, `TileRead.svelte`, que reutiliza `reader/render.ts` y `WordList.svelte`.
- **Backend nuevo:** sí: un puente de los mensajes del lector al menú.

---

## 9. Lector

### Mejoras de lo que ya hay

**Lc1. El lector con mando.**
- **Qué:** hoy el lector solo responde al teclado (T, E y A) y al ratón (`Reader.svelte:431-446`). La propuesta es añadir la Gamepad API:
  - cruceta: palabra y línea;
  - A: definición;
  - X: Anki;
  - Y mantenido: traducción;
  - LB y RB: línea anterior y siguiente;
  - View: glosario.
- **Por qué:** es requisito para Lc2 y para leer recostado.
- **Esfuerzo:** M.
- **Toca:** `Reader.svelte` y `WordList.svelte`.
- **Backend nuevo:** no.

### Funciones nuevas

**Lc2. El lector en la tablet, como segunda pantalla.**
- **Qué:** la novela se juega en la tele y la tablet muestra el lector: un toque en una palabra da su definición, y otro la manda a Anki.
- **Por qué:** es el uso natural de la tablet en el sofá.
- **Esfuerzo:** L.
- **Toca:**
  - el servidor del lector, que hoy solo escucha en `127.0.0.1` (`reader/server.rs:89`) y comprueba localhost (l.251): habría que pasarlo por el servidor remoto con token;
  - una ruta nueva en `mobile/`.
- **Backend nuevo:** sí.
- **Riesgo:** seguridad, porque el lector queda expuesto a la red.

**Lc3. Palabras de hoy.**
- **Qué:** al cerrar la novela, la lista de las palabras consultadas en el diccionario durante la sesión, con dos acciones: A las manda a Anki y X las marca como conocidas.
- **Por qué:** lo consultado se olvida si no se repasa ese mismo día.
- **Esfuerzo:** M.
- **Toca:** `reader/` y la hoja de fin de partida (I4).
- **Backend nuevo:** sí, registrar las consultas.
- **Duda:** no está claro si hoy se guardan.

---

## 10. Tablet

### Mejoras de lo que ya hay

**T1. Despertar y jugar en un paso.**
- **Qué:** si el PC duerme, pulsar Jugar manda el Wake-on-LAN, espera a que el PC responda y lanza el juego. Hoy el despertar es un botón aparte (`tablet.ts:22`).
- **Por qué:** es una sola acción desde el sofá en lugar de tres.
- **Esfuerzo:** M.
- **Toca:** `mobile/src/tablet.ts`, `streaming.svelte.ts` y el estado sin conexión de `App.svelte:285`.
- **Backend nuevo:** no.

**T2. «Jugar en la tele».**
- **Qué:** lanzar el juego en el PC sin abrir Moonlight (`setAfterLaunch`, `tablet.ts:39`). La tablet queda como mando a distancia y pantalla compañera: menú, tiempo y logros.
- **Por qué:** cuando se juega en la tele conectada al PC, el streaming sobra.
- **Esfuerzo:** S.
- **Toca:** `tablet.ts` y la ficha del juego en la tablet.
- **Backend nuevo:** no.
- **Duda:** confirmar que no existe ya.

### Funciones nuevas

**T3. Repaso de frases sin el PC.**
- **Qué:** la tablet guarda las frases pendientes en IndexedDB, como hace el móvil con su instantánea (`mobile/src/lib/cache.ts`). Las notas del repaso se suben al reconectar con `phrases_grade`.
- **Por qué:** permite repasar en la cama o fuera de casa, sin encender el PC.
- **Esfuerzo:** L.
- **Toca:** `cache.ts`, `Phrases.svelte` (modo sin conexión) y una cola de notas pendientes.
- **Backend nuevo:** sí, poco: aceptar la nota con su hora real.

---

## 11. Ajustes

### Mejoras de lo que ya hay

**A1. Buscar en Ajustes.**
- **Qué:** Y, que ya significa «buscar» en toda la app (CDM-2), filtra las filas por su rótulo y su descripción. Hay unas 90 filas (`Settings.svelte:29-95`).
- **Por qué:** con el mando, encontrar un ajuste concreto entre secciones es lento.
- **Esfuerzo:** S–M.
- **Toca:** `Settings.svelte` y la navegación de Ajustes en `controller.svelte.ts`.
- **Backend nuevo:** no.

**A2. Horario nocturno.**
- **Qué:** entre dos horas elegidas: sin sonidos de interfaz ni de captura, sin vibración y con el tema «Noche ahumada» automático.
- **Por qué:** se juega de noche con más gente en casa.
- **Esfuerzo:** S.
- **Toca:** `types.ts` (`Config`), `sound.ts` y `App.svelte` (tema). El sonido de captura se hace en el backend: hay que leer ahí el mismo ajuste.
- **Backend nuevo:** mínimo.

---

## 12. Transversal

**X1. Historial de avisos (mejora).**
- **Qué:** los avisos duran entre 1,6 y 4 s (`controller.svelte.ts:72`) y desde lejos se pierden. Se guardan los últimos 30 y se abren desde la barra superior (`TopBar.svelte`) o desde Start › «Avisos».
- **Por qué:** «¿Qué ha dicho?» es una pregunta frecuente con el mando en la mano.
- **Esfuerzo:** S–M.
- **Toca:** `toast` y `toastErr` en `controller.svelte.ts`, `TopBar.svelte` y una hoja nueva.
- **Backend nuevo:** no.

**X2. Volver donde estabas (función nueva).**
- **Qué:** al abrir el visor, si se cerró hace menos de 2 h, vuelve a la misma pantalla: categoría, pestaña y juego.
- **Por qué:** se sale a jugar y se vuelve, una y otra vez.
- **Esfuerzo:** S.
- **Toca:** `store.svelte.ts` (`view`, `p`, `t`, `titlesTab`) guardado en `localStorage`, y `boot()` (`controller.svelte.ts:2369`).
- **Backend nuevo:** no.

---

## Resumen por valor y esfuerzo

1. I1 Repaso de frases en Inicio (S)
2. B2 Búsqueda sin tildes y por iniciales (S)
3. B1 Contexto de la captura (S)
4. L1 Al terminar, el siguiente (S)
5. B4 Partidas y Frases en la ficha (S)
6. Q1 Favorita desde el menú del juego (S)
7. E1 Cuánto tardaste en terminarlo (S)
8. I3 Recuerdos «Tal día como hoy» (S–M)
9. R1 Aviso de racha en peligro (S–M)
10. L2 Próximamente con fecha de salida (S)
11. B7 Clasificar en lote los juegos sin estado (S–M)
12. Q2 Temporizador de descanso y hora de dormir (S–M)
13. X1 Historial de avisos (S–M)
14. G1 Cerca del 100 % (S)
15. L4 Elegir por mí (S)

Grandes de mucho valor para después: Lc2 (el lector en la tablet), Q3 (la frase en el menú del juego), I4 (hoja de fin de partida, junto con A5) y E4 (Tu mes).

## Dudas abiertas

- **I3:** dónde viven los Recuerdos, en Inicio (depende de H1) o en el Álbum de cada categoría.
- **T2:** confirmar que la tablet no puede ya lanzar sin streaming.
- **Lc3:** comprobar si el lector guarda hoy las consultas al diccionario.
- **E6:** decidir si se acepta depender de una API no oficial (HowLongToBeat).
