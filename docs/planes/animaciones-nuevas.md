# Animaciones nuevas: Cristal elástico y Burbuja

Rama AN de Unificador. Maqueta elegida: `docs/maquetas/animaciones-nuevas/1-cristal.html` (Cristal elástico, el de siempre). Como opción en Ajustes › Apariencia: `4-burbuja.html` (Burbuja). Las otras tres maquetas se descartan.

## Decisiones

- Ajuste nuevo `motionStyle`: `"cristal"` (por defecto) o `"burbuja"`. Se guarda en la config del núcleo (`visor-core/src/config.rs`) con su prueba; un valor desconocido vuelve a `"cristal"`.
- Con «reducir movimiento» del sistema (`calm()`) no se anima nada, como hoy.
- La tablet se queda con sus transiciones de ahora (quita la pantalla vieja al instante y va justa de GPU).
- Todo en el escenario de 1280×720 y con los tokens de movimiento (`--d-*`, `--e-*`).

## Cómo encaja

- `src/lib/motion.ts`: el «fantasma» que crece desde lo pulsado (panel de cristal con recorte `inset()` en Cristal, círculo en Burbuja), su vuelta al volver, la entrada de los elementos y la onda de Burbuja.
- `go()` guarda el rectángulo y los colores (`--f1`/`--f2`) del elemento enfocado antes de cambiar de pantalla; `intro()` (al montar la pantalla nueva) lanza la animación de ida o de vuelta según `app.anim`.
- `#screen` lleva `z-index` 2 y la que se va 0; el fantasma va en 1 al abrir y en 3 al volver.
- Abrir un juego en Cristal sigue con el vuelo de la portada (transición compartida); en Burbuja usa la burbuja.
- Foco: Cristal levanta la casilla unos píxeles; Burbuja la hace temblar como gelatina y suelta una onda (contorno que se expande).
- Pulsar y tope: Burbuja aplasta la casilla y lanza un anillo; Cristal deja los de ahora.

## Pasos

AN-3 tokens y utilidades · AN-4 pantallas y volver · AN-5 foco y pulsación · AN-7 ajuste Burbuja · AN-6 `npm run check`, `cargo test -p visor-core` y prueba en el navegador.
