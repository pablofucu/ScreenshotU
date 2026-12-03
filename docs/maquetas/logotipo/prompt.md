# Prompt del logotipo

Brief para un diseñador o para un generador de imágenes (Midjourney, DALL·E, Ideogram, Recraft…). Las propuestas dibujadas están en `index.html`, en esta misma carpeta.

## Cómo debe ser

- **Qué es la app:** el Visor de capturas, una biblioteca de escritorio y tablet de las capturas de pantalla de tus juegos, ordenadas por plataforma, con estadísticas, rachas y «Mi lista». Se maneja con mando de Xbox y se ve en una tele.
- **Idea:** juntar *capturar un momento* (lente, obturador, esquinas de recorte, foto) con *videojuegos* (mando, botones de colores), sin que sea un icono de cámara ni de mando genérico.
- **Color:** los siete del arcoíris de la app, en este orden: rojo `#E8384F`, naranja `#F27A1A`, amarillo `#F2B807`, verde `#3BB54A`, azul `#00A0D8`, añil `#3F63E0`, violeta `#9A4BD8`. Se pueden aclarar en degradado, nunca apagarlos.
- **Estilo:** «Wii U glass»: claro, redondeado y amable. Base de cristal blanco a gris azulado (`#FFFFFF` → `#E3E8F0`), brillo suave arriba y sombra azulada (`#1B2540`) debajo. Sin texturas ni ruido.
- **Forma:** squircle con esquinas muy redondas (radio cercano al 23 % del lado), una sola figura central grande que llene alrededor del 70 % del icono.
- **Legible en pequeño:** tiene que reconocerse a 16 y 32 px (barra de tareas, pestaña). Pocas piezas, trazos gruesos, nada de detalles finos.
- **Fondos:** debe funcionar sobre claro (`#ECEEF2`) y oscuro (`#0F1218`).
- **Nada de:** texto ni letras dentro del icono (salvo que sea un monograma), emojis, estilo realista o 3D brillante tipo plástico, contornos negros, logotipos de consolas o marcas reales (Xbox, Nintendo, PlayStation, Steam).
- **Acompañante:** al lado, el nombre «Visor de capturas» en una redondeada gruesa (M PLUS Rounded 1c o Nunito, peso 800), color `#1B2333`.
- **Entrega:** SVG vectorial, cuadrado de 512 × 512, además del PNG a 1024 px para generar los iconos de Tauri y de la tablet.

## Prompt (en inglés, que los generadores entienden mejor)

```
App icon for "Visor de capturas", a desktop and tablet app that collects and organizes video game screenshots.
A single bold central symbol that merges capturing a moment (camera shutter, lens, screenshot crop corners or a photo)
with video games (gamepad, colorful face buttons). Rounded squircle icon, soft light "Wii U glass" style:
frosted white-to-pale-blue-grey base (#FFFFFF to #E3E8F0), gentle top gloss highlight, soft bluish drop shadow.
Use exactly the seven rainbow colors as flat or softly graded fills: red #E8384F, orange #F27A1A, yellow #F2B807,
green #3BB54A, blue #00A0D8, indigo #3F63E0, violet #9A4BD8.
Friendly, rounded, playful but clean, flat vector illustration, thick shapes, very few elements,
readable at 16x16 and 32x32 pixels, centered, symbol fills about 70% of the icon.
Works on light and dark backgrounds. Vector, SVG-ready, 1024x1024, plain background.
```

**Negative prompt** (si el generador lo admite):

```
text, letters, words, watermark, emoji, photorealistic, glossy plastic 3D, thin lines, fine details, black outlines,
gradient noise, texture, Xbox logo, Nintendo logo, PlayStation logo, Steam logo, cluttered, multiple objects
```

## Variantes del prompt por propuesta

Sustituye la frase del símbolo central por la de la propuesta que quieras explorar:

1. **Obturador arcoíris:** `a camera aperture with seven blades, one per rainbow color, dark glass lens with a white glint in the center`
2. **Visor de captura:** `full rainbow diagonal gradient squircle with four thick white screenshot crop corners and a white four-point sparkle in the middle`
3. **Pila de capturas:** `three rounded photo cards fanned out, back ones violet and red, front one white with a blue sky, white mountains and a yellow sun`
4. **Mando con lente:** `a rounded indigo-to-violet gamepad whose left stick is a camera lens with a rainbow ring, four colorful face buttons on the right`
5. **Monograma V:** `a letter V built from seven parallel rainbow stripes, hollow center, flat tops`
6. **Arcoíris en el marco:** `a white rounded picture frame with a rainbow arch rising from small white clouds on a pale sky`
