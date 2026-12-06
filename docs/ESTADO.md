# Estado del proyecto

Única lista de proyectos. Se actualiza en el mismo commit que cambia el estado de algo. Revisado el 11-nov-2026 contra el historial de git (el tablero Kanvas retirado ese día estaba desfasado: daba por «propuesto» trabajo ya subido).

## En curso

| Proyecto | Plan | Hecho | Siguiente paso |
|---|---|---|---|
| Interfaz y estadísticas | [planes/interfaz-pendiente.md](planes/interfaz-pendiente.md) (anexo: [planes/resumen-semanal.md](planes/resumen-semanal.md)) | R1 (`weekReview` con tests), E1 (pestañas Semana, Terminados, Panorama), E2 y E3 (Semana con chips y columnas por categoría; pendiente probar en la app real la lectura japonesa) | E4: pestaña Terminados. Después E5–E6, R3–R6, L1–L3 (Mi lista), H1 (Inicio), C1 (Colecciones), A1–A5 (animaciones) |
| Tablet con la interfaz nueva | [planes/tablet-interfaz.md](planes/tablet-interfaz.md) | Maqueta B «En su sitio» elegida; código subido (17-nov): lienzo 1280×800, acciones táctiles en su sitio, pulsación larga, 44 px, visor con pellizco, menú sobre el juego a 16:10 | **Probar en la POCO Pad** (TCL-10) |
| Capturas de Switch por USB | [planes/switch-usb.md](planes/switch-usb.md) | Plan y rama CDS (5-dic): leer la consola por MTP con el cable, mismo destino que el álbum, sin repetir lo que ya trajo el álbum | Reconocimiento hecho y primera importación a mano (5-dic: 2.014 fotos). Sigue el núcleo (CDS-3): leer fecha y juego del nombre |
| Rachas con días libres | [planes/rachas.md](planes/rachas.md) | Reglas de días libres (2 cada 7, deuda pagada con lo leído de más en 7 días, meta diferida) con pruebas; pantalla de racha nueva (velas); Inicio, menú sobre el juego, avisos y tablet; hucha retirada | Probarlo en la app real (pantalla de racha, aviso «Día libre recuperado», tablet) y, si va bien, archivar el plan |
| Revisión a fondo de la interfaz | [planes/revision-interfaz.md](planes/revision-interfaz.md) | 110 fallos por código y repaso en la tele (3-dic); arreglados casi todos (RAF-7, RAF-8), con pruebas y repaso en la app | Elegir las propuestas (RAF-10, [propuestas-revision.md](propuestas-revision.md)) y, si van bien en la tele, archivar el plan |
| Arreglos de la tablet (ADL) | sin plan (rama ADL en Unificador) | 4-dic: asistente sin la barra ni las pestañas del móvil y con paso de accesibilidad, pantalla de arranque con el logo nuevo, X para cerrar el menú sobre el juego, menú más rápido (foto del fondo), logo y «Volver a la partida» de la ficha en su sitio, tablet más ligera | Compilar la APK, probarlo en la POCO Pad y medir en `quickmenu.log` cuánto tarda ahora el menú |
| Estadísticas legibles (EL) | sin plan (rama EL en Unificador) | 4-dic: barras de Semana enteras (chocaba el nombre de clase `.sw`), Terminados con carátulas de un solo tamaño, flechas táctiles de semana y categoría que funcionan | Verlo con la biblioteca real en el PC y en la tablet |
| Revisión general (RGD) | [planes/revision-general.md](planes/revision-general.md) | 4-dic: revisión por código y en el navegador; arreglados el menú sobre el juego (cerrar, captura, deshacer), visor con captura rota, textos del Catálogo, fechas con año, Terminados sin portada, Tu año y Logros | Segunda tanda hecha el mismo día (cabecera del Catálogo, Terminados, Días, Tu año, hook, Nintendo, tokens). Falta verlo en la tele y archivar el plan |
| Transiciones desde cero (TDP) | [planes/transiciones.md](planes/transiciones.md) | 5-dic: diagnóstico del parpadeo, maqueta elegida «Acercar» y motor nuevo en la app (pantallas y modales pieza a pieza, sin fundir contenedores con cristal; fuera Cristal, Burbuja y su ajuste). Probado en el navegador | Probarlo en el monitor y en la tele (TDP-7); si va bien, archivar el plan |
| Logros: rarezas e interfaz (LRE) | [planes/logros-interfaz.md](planes/logros-interfaz.md) | 5-dic: rarezas de Steam arregladas (Steam renombró el método a `GetGlobalAchievementPercentagesForApp`; migración 21 vuelve a pedir los juegos marcados sin datos; el centro de logros pide las que faltan) | Interfaz nueva aplicada (5-dic): centro con medallero y estantería, ficha con lista por rareza y medallas, copa de platino. Falta verla en la tele con datos reales y archivar el plan |
| Ajustes nuevos (AN2) | [planes/ajustes.md](planes/ajustes.md) | 5-dic: elegida la maqueta B; hecho: riel de secciones con iconos, grupos, interruptores y ‹ › visibles, botones de acción y vista previa en vivo (tema, logros, títulos, capturas, colecciones, mando, teclado, ratón, audio, monitor, metas) | Verlo en la tele con la biblioteca real (AN2-4); después, buscar en Ajustes con Y |
| Juego primero (AES, MP) | [planes/juego-primero.md](planes/juego-primero.md) | 6-dic: plan, inventario, medidor (`scripts/medir-partida.ps1` con PresentMon) y la app en silencio sin medir: ventana principal dormida con el juego delante, prioridad baja salvo el atajo, vigilante por PID, logros solo si cambian, trabajo de disco aplazado, animaciones quietas | Probarlo con un juego (alt-tab, cerrar el juego, bandeja, streaming, rapidez del menú) y medir: AES-3 con la versión instalada y AES-9 con la nueva. Después, MP (modo partida) |

## Siguiente (empezados, con trabajo pendiente)

| Proyecto | Plan | Hecho | Qué falta |
|---|---|---|---|
| Magpie y táctil en la tablet | [planes/magpie-tablet.md](planes/magpie-tablet.md) | A1, A2, B0, B1, B2 | A5 (pruebas de streaming y nitidez, las hace el usuario), A3 (modo de escalado **por juego**, decidido el 12-nov), A4 (recalcular al reconectar), B3 (explicarlo en Ajustes) |
| Tablet: menú sobre el juego y volver a la partida | [archivo/plan-tablet.md](archivo/plan-tablet.md), [archivo/plan-volver-partida.md](archivo/plan-volver-partida.md) | Código subido (T1–T4, volver a la partida, menú con la interfaz del overlay) | **Probar en la tablet real** y compilar la APK. Por confirmar si siguen pendientes: ocultar en la tablet las opciones que solo valen en el PC y la adaptación táctil (objetivos de 44 px, pulsación larga) |
| Multi-PC | [planes/multi-pc.md](planes/multi-pc.md) | Fases 1–5 (dispositivos, cliente PC, instalaciones en clientes, partidas de viaje, Tailscale) | Prueba con dos PCs en la red (1G). La fase 6 (nube personal) queda aparcada (12-nov) |
| Acento vivo | [planes/acento-vivo.md](planes/acento-vivo.md) | Pasos 1–4 (repaso visual sin fallos, 15-nov) | Cierre: verificar tokens en todos los componentes (AVY-2) y decidir el texto blanco sobre `--arc-*` claros |
| Guía de diseño | [guia-diseno.md](guia-diseno.md) | Fases 0–6 de la migración | Fase 7 |

## Decisiones que esperan al usuario

- **Inicio (H1):** confirmar los retoques A–D de [maquetas/menu-principal/](maquetas/menu-principal/).

## Aparcado

- **Colecciones (C1):** aparcado el 12-nov. Quedan las maquetas A–E en [maquetas/colecciones/](maquetas/colecciones/) sin elegir.
- **Nube personal (Multi-PC, fase 6):** aparcada el 12-nov.
- **Parpadeo de Inicio en la tele 4K:** aparcado el 3-dic sin resolver. La imagen que compone Windows está limpia; no es el cable, la potencia, los 30 Hz, el desfase con el monitor principal ni la pantalla completa. Lo siguiente es probar el modo de imagen de la tele, el VRR y el HDR ([referencia/parpadeo-inicio-tele.md](referencia/parpadeo-inicio-tele.md)).

- **Switch, importar capturas al conectar la consola:** en curso por cable USB (arriba). El tiempo de juego de Switch está terminado y publicado, y desde el 22-nov cuenta en todas las estadísticas por fechas (días sin hora: suman tiempo y días, y desde el 4-dic cada día jugado cuenta como una sesión; no cuentan para la sesión récord ni la hora favorita). Desde el 4-dic los juegos de Switch jugados en la consola pasan solos a «Jugando» en Mi lista (rama SDS); falta verlo con la cuenta real. Las capturas por la cuenta de Nintendo están terminadas.
- **Ideas con maqueta y sin plan:** comparador de capturas A/B y salvapantallas de ambiente ([maquetas/ideas/](maquetas/ideas/)); exportar .apkg y ritmo de lectura ([archivo/propuestas-antigravity.md](archivo/propuestas-antigravity.md)).
- **Propuestas nuevas sin decidir:** [propuestas-mejoras.md](propuestas-mejoras.md).

## Terminado (planes en `archivo/`)

Álbum de Nintendo (5-dic, ÁDN, v2.14.1: login propio, nxapi, Coral, descarga a `Switch/<juego>` sin duplicados, al abrir y una vez al día; el álbum de Nintendo guarda solo 100 ficheros de 30 días; [archivo/album-nintendo.md](archivo/album-nintendo.md)), Semana y navegación de Estadísticas (25-nov, SYN, v2.9.0: riel lateral de categorías, LB/RB categoría común a Semana, Días y Terminados, barras apiladas y metas en cuadritos; rehecha fiel a la maqueta el 1-dic, SFA, sin llamas, velas ni lunas; [archivo/estadisticas-semana.md](archivo/estadisticas-semana.md)), Rediseño de Estadísticas en tres niveles (22-nov, RDE; [archivo/estadisticas-rediseno.md](archivo/estadisticas-rediseno.md); sustituye a «Estadísticas en una pantalla», EEU; sin probar con la biblioteca real), Arreglos de interfaz (14-nov, ADI-1 a 16; [archivo/arreglos-interfaz.md](archivo/arreglos-interfaz.md)), Emparejamiento nuevo (12-nov: solicitud con 4 cifras o billete de un solo uso, Conexiones en el PC principal y en el cliente, tablet con Artemis; [archivo/emparejamiento.md](archivo/emparejamiento.md); falta probarlo con dispositivos reales), Revisión del 9 de noviembre (fases 2 y 3), metas de juegos, menú del juego, overlay (v3 es el último), tiempo de juego de Switch (fases 1–4), streaming a la tablet T1–T4, lectura de estudio, versiones 1.4.0 y 1.7.0.
