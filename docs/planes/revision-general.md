# Revisión general del 4-dic (RGD)

Cuatro revisores leyeron el código por zonas (navegación y biblioteca; estadísticas y rachas; ajustes, logros y Nintendo; menú sobre el juego, lector y tablet) y se recorrió la app con `?mock` a 1280×720. `npm run check` limpio, `node --test` 92/92 y `cargo test -p visor-core` 353 en verde antes y después.

De la revisión del 3-dic ([revision-interfaz.md](revision-interfaz.md)) casi todo está arreglado en el código: teclado en pantalla con Y en el Catálogo, búsqueda sin tildes con chip, foco tras filtrar, aviso sin resultados, Start con Mi lista vacía, mosaico de logros con foco, «Dónde guarda» opaco, textos de semanas pasadas, «Partidas 0», etc.

## Arreglado hoy

- **Menú sobre el juego:** si cerrar el juego falla, el menú ya no se cierra y el aviso se ve; la captura avisa si falla; al reabrir el menú (otra partida) los borrados pendientes se tiran y «deshacer» no mete una captura de la sesión anterior.
- **Visor:** una captura que no se puede decodificar enseña «No se pudo abrir esta captura» en vez de una imagen rota.
- **Catálogo:** la línea de «Ningún juego» con búsqueda ya no se corta («que contenga «zzz» · X borra la búsqueda»); la pista X ya no dice «Jugar» con el foco en un chip; «Última captura» lleva el año si no es el actual (todas las fechas cortas).
- **Ficha:** «Últimos 7 días» con menos de una hora dice «45 min», no «0 h 45 min».
- **Terminados:** las tarjetas sin portada en celdas pequeñas llevan el icono de la categoría en vez de quedar vacías.
- **Tu año:** «60 min» pasa a «1 h»; mejor racha 0 dice «Sin racha».
- **Logros:** el error ya no repite «No se pudieron cargar» en el título y el texto.
- **Ajustes › Nintendo:** con un error, la fila enseña el error y además qué hace A.

## Queda pendiente (por orden)

1. **Cabecera del Catálogo:** con chips, el título sigue cortándose (~25 letras, «Zelda: Tears of the Kingd···») y «Última partida…» también. Pasar los datos a una segunda línea o quitar «Por color» de la cabecera.
2. **Menú del juego (ActionMenu):** panel de 620 px en una columna; etiquetas largas con elipsis («Grafismos (SteamGrid…»).
3. **Terminados:** con meses llenos las carátulas quedan diminutas (dos por celda, ~20 px); valorar una fila por mes o desplazar.
4. **Días y rachas:** «Hoy (desde las 7:00)» junto a días contados desde medianoche. Es una decisión: unificar o explicarlo en la misma línea.
5. **Tu año › Más capturas en:** títulos parecidos se ven iguales (tres «The Legend of Heroes: Trail…»).
6. **Lector:** el resultado de Anki de otra línea o con el modal cerrado se descarta sin aviso (`reader/Reader.svelte` ~260).
7. **Hook de texto:** si un `a.on(...)` falla, los oyentes ya registrados no se quitan (`hook/App.svelte` ~153).
8. **Nintendo (Rust):** `lock().unwrap()` en `nintendo/sync.rs`, `import.rs`, `art.rs`; un pánico envenena el mutex y tumba la app. Usar `unwrap_or_else(|e| e.into_inner())` como `login.rs`. Lo dejo para la sesión que trabaja en el álbum de Nintendo (tiene cambios sin subir en esa carpeta).
9. **Colores fijos en vez de tokens:** `Titles.svelte` (#fff, #8a93a3), `Shelf.svelte` (dorados), `racha/RachaHero.svelte`, `racha/VelasSemana.svelte`, `stats/GameLevel.svelte`, `Saves.svelte` (.savedet, .tog), `AchievementCard.svelte`.
10. **Menores:** «2 días libres» escrito a mano en vez de `FREE_MAX` (ReadCard, DiasLibres, RachaHero); `catalogLetter` sin uso en `store.svelte.ts`; temporizadores sin limpiar en `library.svelte.ts` (restartSoon) y `ResumePill.svelte`; en Tu año, si no hay juego top, la tarjeta 1 repite la de comparación.

## Descartado al comprobarlo

Avisos de los revisores que no eran fallos: «Vuelve el …» de los días libres (la ficha vuelve el día del plazo), redondeo de la partida más larga en CatLevel, zonas táctiles de la tablet (ya llegan a 44 px con `::after`), «Desktop» en Ajustes de la tablet (es el nombre de la app en Sunshine), `ask`/`confirm` de la tablet (nadie los usa), temporizador del visor (ya se limpia).
