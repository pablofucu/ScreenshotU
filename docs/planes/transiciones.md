# Transiciones de pantalla desde cero

Rama TDP de Unificador. Sustituye a «Animaciones nuevas» (Cristal elástico y Burbuja, rama AN, [archivo/animaciones-nuevas.md](../archivo/animaciones-nuevas.md)), que el 5-dic Pablo da por mala: en el monitor a veces se ve raro y en la tele parpadea todo el rato al entrar y salir de pantallas y menús.

## Diagnóstico (TDP-1)

Repaso de `src/lib/motion.ts`, `intro()` y `go()` en `src/lib/controller.svelte.ts`, `screenOut` y `modalOut` en `src/App.svelte` y las reglas de `src/app.css`. Hay cinco causas, y las dos primeras bastan para explicar el parpadeo.

1. **Se funde un contenedor que tiene cristal dentro.** Al entrar, `enter()` anima la opacidad de `#screen` entero (`root.animate({opacity:[0,1]})`), y al volver `screenOut` funde la pantalla que se va. Un elemento con opacidad por debajo de 1 pasa a ser la «raíz del fondo» (*backdrop root*) de todo lo que lleva dentro. Mientras dura el fundido, cada panel `.glass` deja de difuminar el fondo de colores y difumina solo su propia pantalla, que es transparente. Al acabar el fundido vuelve a ver el fondo de golpe. El resultado es un cristal que cambia de aspecto y da un salto al final de cada transición. En la tele, con el escenario a ×3, se nota más.
2. **El «fantasma» anima `clip-path`.** El panel de color que crece desde la casilla pulsada (y se encoge al volver) cambia su recorte `inset()` o `circle()` en cada fotograma. `clip-path` no lo mueve la GPU: el navegador vuelve a pintar una capa de pantalla completa en cada fotograma. A 3840×2160 son 8 millones de píxeles cada 16 ms, encima de los desenfoques.
3. **Cada tarjeta se anima con escala, desplazamiento y opacidad a la vez.** Cada panel con `backdrop-filter` que se mueve obliga a volver a difuminar lo que tiene debajo en cada fotograma, y su opacidad rompe el cristal de lo que lleva dentro (pastillas, chips).
4. **Dos pantallas con decenas de cristales a la vez.** La que se va se queda debajo, entera, 300-340 ms. Durante ese tiempo hay el doble de desenfoques.
5. **Menús y modales:** el velo (`.scrim`) difumina la pantalla completa mientras las manchas del fondo siguen moviéndose detrás. Las manchas solo se paran (`.moving`) al cambiar de pantalla, no al abrir un menú.

## Reglas del motor nuevo

- Solo se animan `transform` (o `translate`/`scale`) y `opacity`. Nada de `clip-path`, `filter`, tamaños ni posiciones.
- **Nunca se funde un elemento que tenga cristal dentro.** La opacidad va en las hojas: cada cristal se funde él solo (su propio `backdrop-filter` sigue viendo el fondo) y el contenido sin cristal se funde por bloques. Ni `#screen`, ni los carriles (`.ttrack`, `.gtrack`…), ni la pantalla que se va.
- La pantalla que se va desaparece en ≤ 150 ms; no se queda entera debajo.
- Mientras dura cualquier transición (pantalla o menú), las manchas del fondo y el paralaje se paran.
- Duraciones y curvas de la guía de diseño (`--d-*`, `--e-*`).
- La tablet sigue sin transiciones de pantalla. Con «reducir movimiento» del sistema, nada.

## Propuestas (TDP-2)

Tres maquetas en [maquetas/transiciones/](maquetas/transiciones/), todas con el motor nuevo, el cristal y el fondo de la app. Cambia solo el movimiento. Se manejan con flechas, Intro, Esc y M (o con el mando: A, B, Y), y llevan un botón «lento» para verlas despacio. **Conviene abrirlas en Edge, a pantalla completa, en la tele**: si ahí no parpadean, el motor vale.

1. **Acercar:** lo nuevo crece desde la casilla pulsada y lo viejo se aleja; al volver, al revés.
2. **Carril:** lo nuevo entra por el lado hacia el que se avanza, por columnas; al volver, desde el otro lado.
3. **Fundido corto:** lo viejo se apaga y lo nuevo sube 8 px y aparece. Es la opción con menos movimiento.

## Pasos

TDP-3 motor nuevo en `motion.ts` (pantallas) · TDP-4 menús y modales · TDP-5 quitar el fantasma, `leaveMs` y el ajuste Cristal/Burbuja (el campo `motionStyle` de la config se queda y se ignora, sin migración) · TDP-6 `npm run check` y prueba en el navegador · TDP-7 prueba en el monitor y en la tele.
