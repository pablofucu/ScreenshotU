# Semana y navegación de Estadísticas (hecho, v2.9.0)

Rama SYN de Unificador. Maqueta elegida: «Riel lateral» (P-23, opción 1). No se guarda en el repositorio. Las variantes con velas y lunas y con más neón se descartaron.

## Navegación de Mi actividad (Semana, Días y rachas, Terminados)

- **LT/RT**: cambia de pestaña.
- **LB/RB**: cambia de categoría. La categoría es una sola (`app.statsCat`, -1 = todas) y la comparten las tres pestañas. El orden es el del riel: `statsCats()`, con Todas y luego `catRank`.
- **Cruceta**: arriba llega a la tira del periodo (`data-k="per"`). Izquierda y derecha cambian de semana o de año.
- **Ratón**: las flechas usan `pshift:±1` y los elementos del riel `cat:<pi>`.
- View ya no filtra en estas pestañas. Las pistas son las mismas en las tres.

## Semana

- **Riel a la izquierda**: Todas y cada categoría con su color fijo y las horas de la semana. La elegida va en blanco con aro de su color.
- **Resumen (wk0)**, a lo ancho como en la maqueta: a la izquierda el total, la diferencia con la semana anterior, «N de 7 días · media» y la nota de la meta; a la derecha siete tubos con el tiempo de cada día apilado por categoría, una raya blanca a la altura de la meta, el día de hoy con su letra en una pastilla de color y brillo en los días con la meta cumplida.
- **Lo más jugado (wk1)**: hasta cuatro títulos con portada, nombre y tiempo.
- **Metas de la semana (wk2)**: siete círculos por categoría con meta (cumplida, a medias o vacío) y «N de 7». Debajo, los terminados y las etiquetas (hitos, logros, capturas). Con Novelas japonesas la tarjeta es «Lectura en japonés».
- Desde el 1-dic (SFA) sin llamas, velas ni lunas: la racha ya no sale en la Semana.
- Nunca se mezclan categorías: «Todas» solo apila cada una con su color.
