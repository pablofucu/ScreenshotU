# Interfaz de logros (rama LRE)

Objetivo: que la pantalla de logros no se vea vacía, enseñe más información, haga visible la rareza y resulte atractiva (las cuatro quejas del 5-dic).

## Maqueta elegida

`docs/maquetas/logros-interfaz/elegida.html` (5-dic, propuesta P-29):

- **Centro de logros** = propuesta B «Medallero»: medallero arriba (total y una medalla por rareza con cuántos logros tienes de cada una) y las portadas de los juegos en estantería, con anillo de progreso y una franja con los colores de la rareza de lo conseguido. Los juegos al 100 % llevan la **copa de platino** (icono nuevo, azul plateado, el color de Platino en la app) en lugar del anillo y una etiqueta «Platino».
- **Ficha de un juego** = propuesta A «Vitrina»: columna con portada, anillo, progreso por rareza con **medallas** (las del medallero, no gemas) y el logro más fácil que falta; a la derecha, la lista de logros agrupada por rareza con icono, nombre, descripción, rareza (nombre, porcentaje y barra) y fecha.

Descartadas: A y C enteras para el centro, B y C para la ficha.

## Decisiones

- **Categorías intactas:** la estantería del centro sigue agrupada por categoría (una estantería por plataforma con su nombre), como hoy. No se mezclan juegos de categorías distintas.
- Pestañas del centro sin cambios (Juegos, Recientes, Más raros); Recientes y Más raros conservan sus listas y ganan la medalla de rareza en cada fila.
- Rareza: los cinco niveles de siempre (`--rar-0`…`--rar-4`) y «Sin rareza» (`--rar-5`) para logros sin porcentaje; esa medalla solo sale si hay alguno.
- Los logros con progreso (`statMax`) enseñan su barra de progreso en la fila en lugar de la de rareza mientras no se consigan.
- Los ocultos siguen ocultos hasta pulsar X.
- Mando: en la ficha, arriba/abajo recorre la lista (una columna) y la desplaza; LB/RB cambia el filtro; X revela u oculta un secreto e Y cambia la tarjeta de la página del juego, como antes. El modal deja de usar la rejilla de iconos y el globo flotante. (El cambio de orden de la maqueta no se hizo: el orden fijo es de más raro a más común.)

## Estado

5-dic (tarde): copa de platino nueva (dibujo de la persona), medallas con degradado y un emblema por nivel, tick en los niveles completos y en los logros conseguidos, icono de personas junto al porcentaje, barras por nivel en el medallero, tarjeta «Platino conseguido» y contador en la ficha (según su maqueta de AI Studio; sin los botones LB/RB en pantalla).

5-dic: hechos los pasos 1 a 4 (LRE-8, LRE-9, LRE-10), comprobados con `?mock` a 1280×720. Falta verlo en la tele con logros y rarezas reales; después el plan pasa a `docs/archivo/`.

## Pasos

1. **Datos** (`visor-core/src/achievements/mod.rs`, `src-tauri/src/achievements.rs`, `src/lib/types.ts`, `src/lib/mock.ts`): `global_overview` devuelve por juego el recuento por nivel `[conseguidos, total]` ×6; el resumen suma los niveles de todos los juegos. Con prueba en el núcleo.
2. **Centro** (`src/screens/AchievementsHub.svelte`): medallero, estantería por categoría con portadas, anillo o copa de platino y franja de rareza.
3. **Ficha** (`src/screens/AchievementsModal.svelte`, navegación en `src/lib/achievements.svelte.ts`): columna de resumen y lista agrupada.
4. **Comprobar** en el navegador con `?mock` a 1280×720 y con el mando (teclado): `npm run check`, `cargo test -p visor-core`.
