# Parpadeo de Inicio en la tele 4K

Estado: **sin resolver.** Aparcado el 3-dic-2026 a petición de Pablo, tras descartar varias causas. Este documento recoge el síntoma, el equipo, todo lo probado y lo que queda por probar, para no repetir pruebas.

## Síntoma

- En la tele Hisense 4K, en la pantalla de **Inicio**, parpadean los textos y el fondo.
- Pasa con la app en reposo, sin tocar nada.
- En las demás pantallas no se nota.
- En el monitor HP no se ha visto.
- Con la tele a 60 Hz **se ve más** que a 30 Hz.

## Equipo (3-dic-2026)

| Pantalla | Modo | Escala | Papel |
|---|---|---|---|
| HP M27fq (`DISPLAY1`) | 2560×1440 a 75 Hz | 125 % | Principal de Windows |
| AOC 2476WM (`DISPLAY2`) | 1920×1080 a 60 Hz | 100 % | Secundaria, a la izquierda |
| Hisense 4K (`DISPLAY3`, `HEC7018`) | 3840×2160, ahora a 60 Hz (antes 30 Hz) | 300 % (1280×720 CSS) | Donde está el visor |

- Tarjeta gráfica: NVIDIA GeForce RTX 3070, controlador 32.0.16.1088.
- También hay instalado un adaptador virtual SudoMaker (1920×1080 a 60 Hz). El 2-dic era la pantalla principal; el 3-dic ya no.
- En marcha a la vez: Magpie, la superposición de NVIDIA, ShareX, el actualizador de Nefarius VirtualPad y otros. Abajo a la izquierda, sobre la tele, aparece una etiqueta «Copiar elemento Alt» que no es de la app.
- La app (Tauri 2 + WebView2) va a pantalla completa y se mide a unos 75 fps estables, sin fotogramas perdidos. No es falta de potencia.

## Qué se mueve en Inicio en reposo

Inicio es la única pantalla que sigue enviando fotogramas nuevos sin que se toque nada:

- **Fondo:** 9 manchas de color que se desplazan sin parar (`@keyframes drift` en `src/app.css`, insertadas por `bg.blobs` en `src/App.svelte`).
- **Ficha de racha:** la llama, la vela de hoy y el icono en espera laten todo el rato (`src/components/racha/`).
- **Paneles de cristal:** usan `backdrop-filter`, con 35 usos en `src`. Cada fotograma con algo moviéndose detrás obliga a volver a difuminarlos. A 300 % se difumina al triple de resolución.

## Lo probado

| Fecha | Prueba | Resultado | Conclusión |
|---|---|---|---|
| 25-nov | Atribuirlo al cable a 30 Hz | Pablo lo descarta el 2-dic | No es el cable |
| 2-dic | Modo «pantalla grande»: fondo quieto y racha sin latir cuando la ventana pasa de ~2600 px físicos (commit `cce5af1`) | Rechazado: «no quiero que se vea peor». Deshecho en `0289231` | **Quitar animaciones no vale como arreglo**, aunque funcionara |
| 2-dic | Medir rendimiento en la tele | ~75 fps estables | No es potencia |
| 3-dic | Grabar la salida de la tele con Desktop Duplication (`ffmpeg ddagrab`, salida 2, 3840×2160) en reposo en Inicio, 5-6 s, y comparar fotograma a fotograma las zonas que deberían estar quietas | La imagen compuesta **no parpadea**: rótulos de las baldosas, reloj, píldora «Inicio» y «Seguir jugando» cambian como mucho 0,7 niveles de brillo (de 255) entre fotogramas, solo por el fondo de detrás. Ningún fotograma suelto distinto de sus vecinos; brillo global 202-205 sin saltos | Lo que Windows compone está limpio. El parpadeo aparece **después**: al mandar la imagen a la tele o en la propia tele |
| 3-dic | Ver el modo de la tele | Estaba a 3840×2160 a **30 Hz**, aunque ofrece 4K a 60 Hz (y 50/59) | Ver la fila siguiente |
| 3-dic | Tele a **60 Hz** | Sigue parpadeando, y **se nota más** | No es la frecuencia de 30 Hz |
| 3-dic | Tele a 60 Hz y monitor HP también a 60 Hz (59,94), para igualar el ritmo de las dos | Sigue parpadeando | No es el desfase de frecuencias entre la pantalla principal (75 Hz) y la tele |
| 3-dic | App **en ventana** (sin pantalla completa) en la tele | Sigue parpadeando | No es el modo especial de pantalla completa (volteo directo o *independent flip*); pierde peso el MPO ligado a pantalla completa |

Tras cada prueba se dejó todo como estaba: HP a 75 Hz y visor a pantalla completa. La tele se queda a 60 Hz, como la dejó Pablo.

### Aviso sobre una medida engañosa

`ddagrab` dio unos 72-77 «fotogramas» por segundo incluso con las dos pantallas a 60 Hz, cosa imposible si fueran composiciones reales. Cuenta también actualizaciones parciales, así que **sus intervalos no sirven para medir el ritmo de la app**. Sí sirven sus imágenes, que son lo que Windows ha compuesto.

## Qué queda en pie

Lo que Windows compone está limpio, y el fallo sigue igual en ventana, con las frecuencias igualadas y a 30 o 60 Hz. Por eso el origen está, con más probabilidad, en el último tramo:

1. **El procesado de la propia tele.** Atenuación local, contraste o retroiluminación dinámicos, o el procesado de movimiento. Una tele que ajusta el brillo según el contenido «bombea» cuando hay manchas de color moviéndose sin parar sobre un fondo claro. Encaja con todo:
   - solo en Inicio, la única pantalla con contenido vivo;
   - no se ve en el monitor HP, que no tiene ese procesado;
   - se nota más a 60 Hz, porque el procesado reacciona más deprisa;
   - las capturas salen limpias, porque la captura se hace antes de la tele.
2. **Frecuencia variable (G-SYNC / VRR / ALLM) entre la NVIDIA y la tele.** Con fotogramas que no llegan a ritmo fijo, algunas teles cambian el brillo. Encaja con que se note más a 60 Hz (a 30 Hz suele quedar fuera del rango de VRR). No se ha comprobado si está activa.
3. **HDR o color avanzado de Windows en la tele**, con el mapeo de tonos dinámico de la tele. No se ha comprobado.

Descartado o casi: cable, potencia, frecuencia de 30 Hz, desfase con la pantalla principal y pantalla completa.

## Siguientes pruebas, si se retoma

En este orden, de más barata a más cara. Ninguna toca la app.

1. **Modo de imagen de la tele.** En el menú de la tele, apagar a la vez la atenuación local, el contraste dinámico, el brillo o la retroiluminación automáticos y el sensor de luz, y desactivar el suavizado de movimiento. Probar también el «Modo juego» o «Modo PC». Si deja de parpadear, la causa es la tele y el arreglo es un ajuste de la tele.
2. **VRR.** Apagar «G-SYNC compatible» en el Panel de control de NVIDIA para la tele, y el VRR o FreeSync en el menú de la tele.
3. **HDR.** En Configuración › Pantalla › HDR de la tele, comprobar que está apagado.
4. **Reproducir fuera de la app.** Abrir en Edge, a pantalla completa en la tele, una página con fondo claro y manchas de color en movimiento (o `http://localhost:5174/?mock` con el servidor de pruebas). Si parpadea igual, no es nada propio de la app.
5. **Solo si las anteriores señalan a la app:** quitar el difuminado en una prueba (`*{backdrop-filter:none!important}` en la consola de Edge), solo para diagnosticar. El arreglo nunca puede ser dejar Inicio peor ni quitar efectos (decisión del 2-dic). Tendría que cambiar cómo se pinta, sin cambiar lo que se ve.

## Herramientas que sirvieron

- Salida de la tele en `ffmpeg`: `-f lavfi -i ddagrab=output_idx=2` (0 = HP, 1 = AOC, 2 = tele).
- Grabar sin pérdidas en gris:
  `ffmpeg -f lavfi -i "ddagrab=output_idx=2:framerate=240:draw_mouse=0" -t 6 -vf "hwdownload,format=bgra,crop=3840:1100:0:0,format=gray" -c:v ffv1 cap.mkv`
  Después, comparar fotograma a fotograma con OpenCV las zonas quietas: diferencia media y píxeles con saltos de más de 40 niveles.
- Modos que ofrece una pantalla: `EnumDisplaySettings` sobre `\\.\DISPLAY3`.
