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

## Arreglado después (segunda tanda, 4-dic)

1. **Cabecera del Catálogo:** en dos líneas, el nombre entero arriba y capturas, horas y última partida debajo.
2. **Menú del juego:** medido a 1280×720, ninguna etiqueta se corta; los «…» son del texto (abren otra pantalla). Sin cambios.
3. **Terminados:** tamaño de carátula por categoría; un mes lleno de una categoría ya no encoge las demás.
4. **Días y rachas:** no se unifica (habría que cambiar cómo cuentan las metas); se explica en la misma línea: «Hoy 0 min de 1 h · la meta cuenta desde las 7:00», y el panel de hoy dice «de 0:00 a 24:00».
5. **Tu año:** los nombres largos se cortan por el medio para que se vea el final («The Legend of He…Cold Steel II»); la tarjeta 1 sin partidas dice «No jugaste a nada en 2026» en vez de repetir la comparación.
6. **Lector:** ya estaba bien (el error de Anki se avisa siempre). Sin cambios.
7. **Hook de texto:** los oyentes se registran por separado; si uno falla, los demás se quitan al cerrar.
8. **Nintendo:** `sync.rs`, `import.rs` y `art.rs` ya no tumban la app con un mutex envenenado. `cargo check` limpio.
9. **Colores:** tokens en Saves, Titles, Shelf, AchievementCard y RachaHero. Se dejan los blancos de VelasSemana (brillos) y GameLevel (texto sobre imagen).
10. **Menores:** `FREE_MAX`/`FREE_WINDOW` en los textos de días libres; fuera `catalogLetter`. Los temporizadores de `restartSoon` y `ResumePill` no causan fallos (la app se reinicia / son avisos cortos) y se dejan.

Queda para otro momento: el resto de la app usa `lock().unwrap()` (unos 220 sitios); solo se cambió Nintendo.

## Descartado al comprobarlo

Avisos de los revisores que no eran fallos: «Vuelve el …» de los días libres (la ficha vuelve el día del plazo), redondeo de la partida más larga en CatLevel, zonas táctiles de la tablet (ya llegan a 44 px con `::after`), «Desktop» en Ajustes de la tablet (es el nombre de la app en Sunshine), `ask`/`confirm` de la tablet (nadie los usa), temporizador del visor (ya se limpia).
