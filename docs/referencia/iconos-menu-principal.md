# Iconos del menú principal (Inicio)

Documentación de cómo están construidos, estilados y coloreados los iconos de la pantalla principal (`Inicio`), y descripción de cada uno.

## Dónde viven en el código

- **Glifos SVG y paleta `RAINBOW`:** [src/lib/icons.ts](../../src/lib/icons.ts)
- **Orden y colores de categorías y espacios:** [src/lib/sections.ts](../../src/lib/sections.ts)
- **Disposición y renderizado de Inicio:** [src/screens/Home.svelte](../../src/screens/Home.svelte)
- **Estilos de teselas, focos, brillos y dock:** [src/app.css](../../src/app.css)
- **Barra superior (logo animado, energía, audio, mando):** [src/components/TopBar.svelte](../../src/components/TopBar.svelte) y [src/components/LogoAnimado.svelte](../../src/components/LogoAnimado.svelte)
- **Norma general de iconos (§9):** [docs/guia-diseno.md](../guia-diseno.md)

---

## Dos familias de iconos

1. **Glifos de ilustración (`viewBox="0 0 120 120"`):** usados en las teselas grandes de categorías y medianas de espacios. Son SVG blancos sobre un fondo radial de acento. Están exentos de la regla de trazo de 24 px (§9 de la guía de diseño).
2. **Iconos de trazo de interfaz (`ic()`, `viewBox="0 0 24 24"`):** usados en el dock inferior, la barra superior y el estado de bienvenida. Usan `fill="none"`, `stroke="currentColor"`, `stroke-width="2"`, `stroke-linecap="round"` y `stroke-linejoin="round"`, de forma que heredan el color del texto.

No se usan emojis ni fuentes de iconos.

---

## Cómo están hechas las teselas de Inicio

### Jerarquía y geometría (4+3 en fila)

Sobre el lienzo de `1280 × 720 px` (`Home.svelte`):

- **Categorías (izquierda, 4 estándar):** teselas de `170 × 170 px`, paso horizontal `190 px`, radio `--r: 34px`, grosor de marco `--bw: 11px`.
  - Si hay más de 4 carpetas/categorías, el tamaño (`catS`) se reduce automáticamente entre `76 px` y `170 px` para que todo quepa en la misma fila.
- **Separador vertical (`.div-v`):** línea de `1 px` (`var(--line-2)`) centrada en el hueco de `36 px` (`DIV_GAP`) entre categorías y espacios.
- **Espacios fijos (derecha, 3):** teselas de `132 × 132 px`, paso horizontal `148 px`, radio `--r: 28px`, grosor de marco `--bw: 9px`.
- **Alineación:** todas las teselas apoyan su base en `y = 264 px` (`CAT_BASE`), y las etiquetas quedan debajo en `top: 280 px` (`19 px / 800` para categorías, `17 px / 800` para espacios).

### Capas visuales de cada tesela (`.glass.plat`)

Cada tesela se compone de varias capas CSS en `src/app.css`:

1. **Marco de cristal (`.glass`):** fondo en degradado vertical translúcido (`--glass-top` → `--glass-mid` → `--glass-bot`), `backdrop-filter: blur(14px) saturate(1.7)` y sombras internas/externas de bisel.
2. **Brillo superior (`.glass::before`):** arco translúcido en el `38%` superior de la caja (sin `mask-image` para evitar RenderPass extra en 4K).
3. **Destello especular (`.glass::after`):** pequeña franja radial blanca en el borde superior izquierdo (`left: 12%`, `top: 3px`, `width: 34%`, `height: 5px`).
4. **Halo de foco (`.plat-glow`):** capa absoluta oculta (`opacity: 0`) que aparece (`opacity: 1`) cuando la tesela tiene el foco (`.plat.f`). Se anima solo por opacidad para no forzar capas GPU permanentes en cada subelemento.
5. **Cara interior (`.face`):** fondo con degradado radial basado en el color de la sección (`--pc`):
   - **Tema claro:** `radial-gradient(125% 105% at 28% 12%, color-mix(in srgb, var(--pc) 26%, #ffffff) 0%, var(--pc) 62%, color-mix(in srgb, var(--pc) 76%, black) 100%)`.
   - **Variante dorada (`.plat.gold`, usada en `vn` / ranura amarilla):** `#fff099` → `#F2B807` → `#b67900` (en claro) y `#ffec85` → `#F2B807` → `#9e6c00` (en oscuro), con sombra cálida en el SVG.
   - **Tema oscuro (`#stage[data-theme=dark]`):** más saturado/luminoso arriba y con borde interior blanco sutil + brillo exterior del color `--pc`.
6. **Glifo SVG:** ocupa `62% × 62%` centrado en `.face`, con doble `drop-shadow` (`0 2px 0 rgba(0,0,0,.10)` y `0 8px 12px rgba(0,0,0,.22)`). En `.plat.gold` lleva `drop-shadow(0 2px 6px rgba(95,55,0,.45))`.
7. **Foco y movimiento:** al enfocarse (`.f`), escala a `1.06` y sube `5 px` (`translate: 0 -5px` cuando `data-motion` está activo); la etiqueta cambia al color de acento (`--pf` en claro, mezcla clara de `--pc` en oscuro). Se respeta `prefers-reduced-motion`.

### Paleta y orden (`RAINBOW` + `sections.ts`)

| Ranura | Color | Hex | Sección por defecto |
|---|---|---|---|
| 0 | Rojo | `#E8384F` | `switch` |
| 1 | Naranja | `#F27A1A` | `pc` |
| 2 | Amarillo | `#F2B807` | `vn` (con clase `.gold`) |
| 3 | Verde | `#3BB54A` | `jvn` |
| 4 | Azul Wii U | `#00A0D8` | `album` |
| 5 | Añil | `#3F63E0` | `stats` |
| 6 | Violeta | `#9A4BD8` | `logros` |

Las carpetas adicionales que no están en `SECTION_RAINBOW` reciben una ranura determinista con `hash(id) % RAINBOW.length`.

---

## Catálogo de iconos del menú principal

### 1. Categorías (teselas grandes, `170 × 170 px`, `viewBox="0 0 120 120"`)

| Clave `ICON` | Sección | Color | Descripción de cómo está dibujado |
|---|---|---|---|
| `switch` | **Switch** | Rojo (`#E8384F`) | Consola portátil en trazo blanco (`stroke-width="7"`): pantalla central (`rect`), Joy-Con izquierdo relleno en blanco con stick en `var(--pc)` (se recorta del color de la tesela) y Joy-Con derecho hueco con stick blanco. |
| `pc` | **PC / Juegos** | Naranja (`#F27A1A`) | Único glifo de tesela con **relleno y degradado** (`linearGradient id="gw"` de `#fff` a `#e9eef5`) en lugar de solo trazo: monitor hueco (`fill-rule="evenodd"`), peana, base redondeada, torre lateral con dos ranuras de unidad y un reflejo diagonal translúcido en la pantalla (`opacity=".35"`). |
| `vn` | **Novelas visuales** | Amarillo (`#F2B807`, `.gold`) | Silueta de busto de personaje arriba (cabeza circular y hombros rellenos en blanco) sobre un cuadro de diálogo inferior con borde blanco (`rect`), etiqueta de nombre sólida a la izquierda, dos líneas de texto y un indicador de avance en flecha (`stroke-width="5"`) abajo a la derecha. |
| `jvn` | **Novelas japonesas** | Verde (`#3BB54A`) | Libro abierto en trazo blanco (`stroke-width="7"`): página izquierda con el carácter hiragana **`あ`** en negrita (`font-weight="800"`, `Yu Gothic UI / Meiryo`) y página derecha con tres líneas horizontales de texto (`stroke-width="5"`). |

*(Extra en `ICON`, no fija en las 4 iniciales: **`saga`**, tres tarjetas/carátulas redondeadas en abanico —izquierda rotada `-12°`, derecha `+12°` y central vertical con relleno translúcido `fill-opacity=".25"`—.)*

---

### 2. Espacios fijos (teselas medianas, `132 × 132 px`, `viewBox="0 0 120 120"`)

| Clave `ICON` | Espacio | Color | Descripción de cómo está dibujado |
|---|---|---|---|
| `album` | **Álbum** | Azul Wii U (`#00A0D8`) | Dos fotos/marcos superpuestos en trazo blanco (`stroke-width="7"`): la trasera rotada `-9°` con relleno suave (`opacity=".22"`) y la delantera horizontal (`opacity=".14"`) con un sol circular sólido y montañas poligonales rellenas (`opacity=".28"`). |
| `statsTile` | **Estadísticas** | Añil (`#3F63E0`) | Tres barras verticales ascendentes con opacidad progresiva (`0.24`, `0.42` y `0.86`) y una línea de tendencia diagonal encima (`stroke-width="5.5"`) rematada por un punto sólido blanco arriba a la derecha. |
| `logros` | **Logros** | Violeta (`#9A4BD8`) | Copa de trofeo en trazo blanco (`stroke-width="7"`): cáliz semitransparente (`opacity=".24"`), dos asas laterales, tallo y base horizontal, con una estrella de cinco puntas maciza en blanco en el centro. |

---

### 3. Dock inferior (`.hdock`, píldoras `.dpill`)

Cada botón es una píldora de `38 px` de alto (`44 px` en tablet) con un círculo de `28 × 28 px` a la izquierda rellenado con degradado vertical basado en `--dc`. El SVG usa `ic()` (`viewBox="0 0 24 24"`) al `58%` de tamaño. Al enfocar (`.dpill.f`), la píldora entera escala a `1.08`, se rellena con `--dc` y el círculo interior pasa a `rgba(255,255,255,.28)`.

| Clave `ICON` | Etiqueta | Color `--dc` | Descripción del glifo |
|---|---|---|---|
| `search` | **Buscar** | `RAINBOW[0]` Rojo (`#E8384F`) | Lupa clásica de trazo: círculo (`r="6.5"`) y mango diagonal desde `(16,16)` hasta `(20.5,20.5)`. |
| `plus` | **Añadir juego** *(oculto en tablet)* | `RAINBOW[4]` Azul Wii U (`#00A0D8`) | Cruz simétrica formada por una línea vertical y una horizontal cruzadas en el centro. |

---

### 4. Barra superior (`TopBar.svelte`)

- **Logo animado (`LogoAnimado.svelte`, `viewBox="0 0 1024 1024"`, `70 × 70 px` en `left: 17px; top: 7px`):**
  Baldosa blanca tipo *squircle* con degradado suave (`#FFFFFF` → `#F2F6FB` → `#E3E8F0`), brillo superior curvo, sombra suave y **colores de marca fijos**:
  - 4 esquinas de enfoque de captura: rojo (`#E8384F`), naranja (`#F27A1A`), azul Wii U (`#00A0D8`) y añil (`#3F63E0`).
  - Cruceta violeta (`#9A4BD8`) con centro translúcido.
  - Dos botones circulares: amarillo (`#F2B807`) y verde (`#3BB54A`).
  - **Animación de entrada:** aparece la baldosa (`scale`), entran las cuatro esquinas en diagonal y hacen un leve cierre de enfoque junto con un destello blanco (`.flash`), después rota/aparece la cruceta y finalmente saltan los dos botones. Se desactiva con `prefers-reduced-motion`.

- **Iconos de acción y estado (derecha, junto al reloj, `22 × 22 px` en botones de `34 × 30 px`):**

| Elemento | Cuándo se muestra | Descripción del glifo |
|---|---|---|
| **Despertar PC** (Wake-on-LAN) | Solo en tablet (`IS_TABLET`) o PC cliente (`pcView.client`) | Símbolo de encendido con arco discontinuo de ondas (`stroke-dasharray="1 3.2"`), SVG inline en `TopBar.svelte`. |
| **Minimizar** | Solo en escritorio (`!IS_TABLET`) | `SET_ICON.minimize`: línea horizontal inferior (`M5 18.5h14`). |
| **Suspender PC** | Siempre | Luna creciente (`stroke-width="2.2"`), SVG inline en `TopBar.svelte`. Requiere doble pulsación; al armarse se pinta en `var(--bad)`. |
| **Salida de audio** | Si `app.audioOutputs.length > 0` | `audioSvg(audioKind(name))`: cambia dinámicamente entre **altavoz** (cono con dos ondas), **auriculares** (diadema y dos copas) o **monitor** (pantalla con pie) según el nombre del dispositivo en Windows. |
| **Mando y batería** | Siempre | Píldora SVG (`30 × 20`) que representa un mando (en `--acc` si está conectado, `--ink-3` si no) con dos puntos blancos; si hay mando primario (`nx.controllers[0]`), añade **4 barras de batería**, porcentaje/banda y un **rayo** verde (`--ok`) mientras carga. |

---

### 5. Estado de bienvenida (sin carpeta configurada)

| Clave `ICON` | Contexto | Descripción |
|---|---|---|
| `import` | Tarjeta `.wicon` (`54 × 54 px`) cuando `!app.config.root` | Flecha vertical apuntando hacia abajo sobre una bandeja abierta inferior (`ic()`, `viewBox="0 0 24 24"`). |
