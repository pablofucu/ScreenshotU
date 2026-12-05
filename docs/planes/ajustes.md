# Ajustes con vista previa (rama AN2)

Elegida el 5-dic-2026 la maqueta **B · Con vista previa** (`docs/maquetas/ajustes/b-vista-previa.html`, P-30).

## Qué cambia

- **Tres columnas** en el mismo modal: riel de secciones (icono + nombre), lista de ajustes y panel de vista previa.
- **Grupos con título** dentro de cada sección. Los grupos salen de la fila, no de la sección: en la tablet o en un PC cliente, que tienen menos filas, los títulos se adaptan solos.
- **Cada fila con su control**: interruptor (valor «Sí» o «No»), ‹ valor › siempre visible (filas que se recorren), botón (acciones; en rojo las que cierran o borran), valor y › (las que abren algo) o solo el valor (informativas).
- **Vista previa en vivo** del ajuste enfocado:
  - Tema: las dos pantallas en miniatura, cada una con sus tokens (`data-theme-sample`).
  - Diseño de logros: la tarjeta real (`AchievementCard`) del juego con más logros.
  - Vista de títulos, cuadrícula y orden de capturas: miniaturas reales de la biblioteca.
  - Estilo de las colecciones: la pestaña con Aurora o con Multicolor.
  - Atajos: el mando dibujado con los botones del atajo encendidos, las teclas o el botón del ratón.
  - Salida de audio y monitor: la lista de salidas o las pantallas, con la elegida marcada.
  - Metas diarias: el anillo con los minutos.
  - El resto: el icono, el valor y la explicación.
- La explicación completa va siempre en el panel (desaparece el recuadro de abajo).

## Qué no cambia

- La navegación con el mando (`controller.svelte.ts`, zonas menú y lista) ni lo que hace cada fila (`settingsAct`).
- Las secciones y sus filas (`SETTING_SECTIONS`), tampoco en la tablet ni en el PC cliente.
- Las categorías de la biblioteca.

## Ficheros

- `src/lib/settingsmeta.ts`: grupo, icono y tipo de control de cada fila (lógica pura) y `tests/settingsmeta.test.ts`.
- `src/lib/icons.ts`: iconos de las filas (`SET_ICON`).
- `src/components/settings/SettingPreview.svelte` y sus piezas.
- `src/screens/Settings.svelte`: maquetación nueva; desplazamiento por píxeles (los títulos de grupo miden distinto).
- `src/tokens.css`: `data-theme-sample` para pintar una muestra con el otro tema.

## Comprobación

`npm run check`, `node --test tests/settingsmeta.test.ts`, recorrido con `?mock` a 1280×720 (todas las secciones, claro y oscuro) y con `?mock&tablet`.

## Estado

- 5-dic: hecho (AN2-3). Probado con `?mock` en claro, oscuro y tablet. Falta verlo en la tele con la biblioteca real (AN2-4).
- De paso: las explicaciones de las metas diarias nombraban colores de anillo antiguos; ahora dicen los de Inicio.

## Después

- Buscar en Ajustes con Y (A1 de `docs/propuestas-revision.md`).
