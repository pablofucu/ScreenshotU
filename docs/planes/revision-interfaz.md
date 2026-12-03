# Revisión a fondo de la interfaz (RAF)

Revisión del 3-dic-2026: cuatro revisores leyeron el código (110 fallos, abajo) y el 3-dic por la tarde se probó la app de verdad en la tele (Hisense 4K, 1280×720 CSS). Las propuestas de mejora están en `docs/propuestas-revision.md`.

## Estado

Arreglado casi todo el 3-dic (RAF-7 y RAF-8), comprobado con `npm run check` limpio, `node --test` (92/92, con pruebas nuevas de búsqueda sin tildes, estadísticas, errores de red y cola de la tablet) y un repaso en la app real:

- **Navegación y biblioteca:** teclas mantenidas, recarga, Y en el Catálogo abre el teclado y busca (sin tildes, con chip «Búsqueda» y mensaje si no hay nada), el foco va a un juego visible, confirmaciones de cerrar juego y pestañas, ancho del menú del juego, cabecera y chips del Álbum.
- **Estadísticas:** textos en pasado para semanas anteriores («esa semana»), «Hoy (desde las 7:00)», el año en fechas de otros años, resumen anual con «A Cerrar» en la última tarjeta, metas con su historial, horas reales frente a horas de días sin hora (Switch).
- **Ajustes, logros y conexiones:** emparejamiento, Nintendo, logros (carga, error, secretos, foco en el mosaico), partidas con panel opaco, sin la fila duplicada de arranque con Windows, errores de red legibles, «Desconectar» se desarma al moverse.
- **Menú sobre el juego, lector y tablet:** los de la lista y la cola de la tablet que no tira órdenes al reconectar.

Los cuatro sueltos, también el 3-dic: los paneles abiertos sobre un juego se reubican por id si el escaneo del arranque cambia la lista (y se cierran si el juego ya no está); «Y Reintentar» en Logros cuando falla la carga; zonas táctiles de 44 px sin recortar en la tablet (segmentos, chips, «Volver» de la barra); en Terminados, si ninguna imagen carga, la tarjeta enseña el nombre del juego.

**Queda pendiente:** ver en la tele la alineación de Partidas y elegir las propuestas (RAF-10).

## Probado en la tele

Siguen fallando (confirmado a la vista):

- Navegación 3: en el Catálogo, Y solo enfoca el campo; sin teclado en pantalla. La búsqueda pasa de una categoría a otra sin chip (de Juegos Switch a Juegos PC). En Mi lista, Y salta al Catálogo con el mismo problema.
- Navegación 4: al filtrar, el foco se queda en un juego que ya no está (cabecera con Zelda, nada enfocado).
- Navegación 5: búsqueda sin resultados, sin aviso (solo «Añadir juego»).
- Navegación 6: Mi lista vacía + Start abre el menú de «The Legend of Zelda» (con «Quitar de la lista»).
- Navegación 9: en el buscador global el resultado 12 recibe el foco fuera de la pantalla; el borde del enfocado sale recortado arriba y abajo.
- Navegación 10 (por código): B con el campo vacío no cierra el teclado en pantalla.
- Navegación 14: «pokemon» no encuentra ningún Pokémon.
- Navegación 15: Cancelar en el teclado en pantalla deja lo escrito.
- Estadísticas 5: «Debes 39 min antes del martes 8» con plazo el martes 8.
- Estadísticas 13: en «Semana pasada» pone «esta semana», «que la semana pasada» y «Terminado esta semana».
- Estadísticas 20: «Última captura 8 ago» sin año.
- Estadísticas 21: el aviso de la semana sigue diciendo «Más tarde».

Nuevos, vistos en la tele:

- Catálogo: el título de la cabecera queda en 4-8 letras («Nice ···», «The Lege···») porque los chips le quitan el sitio.
- Álbum: la fila de chips se corta por la fecha y resolución de la derecha («Novela…»).
- Visor: la píldora de información («Nice to meet ···», «03/12/2026 04:») queda tapada por las pistas.
- Menú del juego: «Grafismos (SteamGrid…» y el título cortados; el panel es estrecho.
- Buscador global: los nombres se cortan a unas 9 letras; siete «The Legen…» iguales. «Escribe el nombre de un juego» con poco contraste sobre el fondo difuminado.
- Semana: «4 de 7 días· media» (falta un espacio). En «Semana pasada», «Tanetsumi_nc · 0 min» entre lo más jugado.
- Ficha: «Horas jugadas 1 h 03» y «Últimos 7 días · 1 h 04 min» (los 7 días superan el total por redondeo).
- Días y rachas: «Racha de meta… Hoy 0 min de 1 h» al lado de «Jueves 3: 1 h 02 min». Es porque el día de las metas empieza a las 7:00 y el resto a medianoche; en pantalla confunde.
- Tu año: Zelda «Partidas 0» con 29 h; en el top 5, «Juegos Switch · 0 partidas». La última diapositiva sigue diciendo «A Siguiente». «Más capturas en»: tres «The Legend of Heroes: Trail···» iguales.
- Terminados: en octubre (Novelas visuales) una tarjeta vacía, sin portada.
- Logros (modal): en el mosaico no hay foco visible ni se mueve con las flechas, pero la pista dice «A Seleccionar»; «11 por conseguir» sale también en la pestaña Conseguidos.
- Ajustes: «Iniciar con Windows» (Acerca de) repite «Arrancar con Windows» (Conexiones).
- Partidas guardadas: el panel «Dónde guarda» es translúcido y se lee mezclado con «Sin copias todavía» y «Copiar ahora» de debajo.

Sin probar en la tele: el menú sobre el juego (hace falta un juego abierto), el lector y la tablet.

## Lista completa de fallos (revisión de código)

## Navegación, biblioteca y visor

1. [grave] controller.svelte.ts:2547-2572 onKeyDown — no filtra e.repeat: mantener Enter/Espacio repite A y Retroceso repite B, saltándose las confirmaciones de dos pulsaciones (restaurar copia, borrar, aprobar emparejamiento). Ignorar repetición salvo para direcciones y lb/rb/lt/rt. Mira si el mando (gamepad) tiene un problema equivalente de autorrepetición de A/B y, si lo tiene, arréglalo igual.
2. [grave] controller.svelte.ts:2304-2316 refreshOnce — guarda categoría/juego/captura antes del await scanLib() y al terminar los restaura a los del principio: si mientras tanto el usuario cambió de categoría o abrió otra ficha, salta solo. Guardar old=app.lib antes del await y, después, recalcular a partir de los app.p/app.t/app.s ACTUALES contra old (por ids).
3. [grave] controller.svelte.ts:1645-1649 + screens/Titles.svelte:265-273 — Y «Buscar» en el Catálogo solo enfoca un <input>, sin teclado en pantalla: con el mando no se puede escribir ni borrar; catalogSearch no se vacía al entrar en otra categoría (runAct 'plat' ~760). Y abre openOsk con onChange sobre app.catalogSearch (como el buscador global), X lo borra cuando hay búsqueda, se vacía al entrar en una categoría; que se vea un chip «Búsqueda: …».
4. store.svelte.ts:610-613, Titles.svelte:237-245, controller.svelte.ts:2489-2491 — al filtrar el Catálogo el foco no se mueve: cabecera de un juego que ya no está, A no hace nada, X lanza el juego invisible. Reajustar el foco a uno válido al cambiar catalogSearch.
5. Titles.svelte:248,325 — con la búsqueda dejando la lista vacía, el aviso habla del filtro «Sin filtro». Nombrar la búsqueda y cómo borrarla.
6. controller.svelte.ts:1561-1579, coleccion.svelte.ts:145-149,219-221 — Start usa app.t aunque el foco no esté en un juego (p. ej. «Nueva colección», colección vacía, Mi lista vacía): sale el menú de otro juego. Usar t solo si el foco está en ese juego (o portada con juego).
7. ops.svelte.ts:211-226 — B en «Carpeta con muchos juegos» mientras carga y luego el escaneo vuelve vacío o con error: popOverlay cierra otro panel. Comprobar app.overlay==='gdir' antes.
8. (probable) controller.svelte.ts:600,616 — paneles que guardan índice del juego (menu.title, statusBar.title, addColl.ti, gameSet.title) en vez de id; tras una recarga caen en otro juego. Guardar id y resolver al aplicar (NO toques release.svelte.ts ni gameset.svelte.ts, los lleva otro agente: si hace falta allí, apúntalo).
9. screens/Search.svelte:37-54 (CSS 74,77) + search.svelte.ts:10 — el resultado enfocado no se desplaza a la vista; las filas de 12 portadas no caben (la 12.ª invisible). scrollIntoView nearest al cambiar foco y permitir desplazamiento horizontal o limitar a lo que cabe con «+N más».
10. osk.svelte.ts:127 + Osk.svelte:42 — B con el campo vacío no cierra el teclado. Que B con valor vacío cancele y que las pistas lo digan.
11. Añade a OskOpts una opción `secret` que enseñe el texto tapado (puntos) en Osk.svelte (para contraseñas y claves; otro agente la usará después).
12. (probable) ops.svelte.ts:239-252,123-142,566-591 — gdirAdd, saveForm y doMove sin bloqueo durante el await: doble A duplica. Bandera de ocupado.
13. library.svelte.ts:164-166,181-182 — en el paso 'done' libraryCmd ignora todo; si falla library_restart el panel queda sin salida. Volver a 'choose' o dejar que B cierre.
14. store.svelte.ts:94 titleMatches — no quita acentos ni normaliza ancho completo; «pokemon» no encuentra «Pokémon». Usar la misma norm que coleccion.svelte.ts:18 más NFKC.
15. search.svelte.ts:71 — openOsk sin onCancel: Cancelar se queda con lo escrito. Restaurar el texto anterior.
16. screens/Shots.svelte:60 frente a controller.svelte.ts:1288-1292 — el Álbum enseña chips de categorías con solo juegos ocultos. Filtrar !t.hidden && t.shots.length.
17. ops.svelte.ts:349-351, controller.svelte.ts:641-643,659-661 — ocultar/quitar/cambiar de categoría un juego abierto desde Inicio o Logros lleva a la lista de su categoría. Respetar detailFrom.
18. controller.svelte.ts:747-754 activate — la acción se lanza 60 ms después aunque ya se haya cambiado de pantalla (A y B rápido abre la ficha igualmente). Comprobar app.animKey.
19. (probable) Detail.svelte:122-127,150 y controller.svelte.ts:786,2519 — la ficha carga los logros con T.id y el modal/Y con gameId ?? dir; y el efecto recarga logros cada vez que se sustituye el objeto del título. Misma clave en los tres sitios y depender solo de esa clave primitiva.
20. ops.svelte.ts:458,463, controller.svelte.ts:1458-1464 — la selección de capturas se mantiene al cambiar de filtro con LB/RB; «Borrar las N» incluye no visibles. Vaciar la selección al cambiar de filtro.
21. ops.svelte.ts:548-559 — «Mover a otro juego» mezcla juegos de todas las categorías y no excluye el propio. Por defecto solo la categoría de la captura (regla del proyecto: no mezclar categorías) y excluir el origen.
22. controller.svelte.ts:2978 — cada vez que la ventana recupera el foco se reescanea toda la biblioteca (14k capturas en disco duro). Limitar a una vez cada 60 s.
23. app.css:185 .cinfo h3 — nombre largo ocupa 2-3 líneas y pisa las pistas. Una línea con elipsis.
24. screens/Library.svelte:82 .lpath{direction:rtl} — desordena rutas con \ final, paréntesis o japonés. unicode-bidi:plaintext o recorte en JS.
25. controller.svelte.ts:2141-2142 — «Desconectar» en la tablet y «Salir de la aplicación» actúan con una sola A. Confirmar pulsando otra vez (src/lib/confirm.ts).
26. controller.svelte.ts:91-101 patchConfig — escrituras de config sin cola (cambios rápidos pueden guardar una versión vieja); error en bruto. Serializar y usar errMessage/toastErr de errtext.ts.
27. controller.svelte.ts:1943-1982 — copia/restauración de seguridad: backupBusy se pone tras el diálogo y restaurar no tiene protección (doble A abre dos selectores o aplica dos veces). Bandera de ocupado desde la primera pulsación.
28. Estadísticas: controller.svelte.ts:1258-1262, store.svelte.ts:455, Stats.svelte:68-70 — Terminados: finYear empieza en el año actual pero statsShift solo recorre app.finYears; si este año no tiene terminados las flechas fallan y no se llega a años anteriores con el mando. Usar la misma lista que StatsFin (finYears ∪ año actual) en el controlador y en perCtl.
29. controller.svelte.ts:1007-1016,2411-2415 — openStats no pone weekOff=0; tras «Ver la semana» desde el aviso, Estadísticas siempre abre en la semana pasada. weekOff=0 en openStats y que openWeekNew ponga -1 después.
30. store.svelte.ts:459-466 firstActivity — no mira los días de consola (Switch): no se puede ir atrás en Semana si solo hay datos de Nintendo. Incluir el mínimo de console.days.
31. store.svelte.ts:470 finYears — cuenta títulos ocultos y finishedYear no. Filtrar t.hidden.
32. connections: si cn.confirm / dv.confirm («pulsa otra vez» en Ajustes › Conexiones) no se desarman al mover arriba/abajo en Ajustes, desármalos desde el controlador al mover (los objetos están en src/lib/connections.svelte.ts y devices.svelte.ts; solo léelos, no los edites).

## Estadísticas y rachas

1. components/racha/VelasSemana.svelte:213-376 — el efecto de la lluvia dorada depende de flowInfo, que se recalcula al cambiar app.now (cada 20 s): la animación se repite cada 20 s. Depender de una firma estable (from/to/amt) o comparar con la anterior.
2. lib/stats.ts:586 — weekReview llama a goalTrack sin el historial de metas: al cambiar la meta a mitad de semana, «N de 7» juzga días pasados con la meta nueva. Pasar goalHistOf(config,key) (si para eso hace falta tocar quien llama desde store/controller, apúntalo y hazlo con un parámetro opcional).
3. lib/readgoals.ts:518,521-529 — readDetail cuenta los días de consola de Switch (tramos inventados a las 12:00) como partidas y en «A qué hora juegas». Marcar tramos de consola en eachSpan y saltarlos en sessions, hours y doneAt.
4. components/ReadRings.svelte:65 — con plazo urgente y left=2 dice «antes de mañana» (se lee hoy). left<=1 ? ' hoy.' : ' como tarde mañana.' (o equivalente correcto).
5. ReadRings.svelte:67-69 y racha/RachaHero.svelte:129 — «Recupera X antes del <deadline>» adelanta un día (deadline es el último día válido) y en Inicio usa el plazo del día libre más reciente en lugar del más antiguo. Usar open[0].deadline y «hasta el …».
6. screens/Year.svelte:85, lib/stats.ts:331-336, screens/Evo.svelte:99 — medias dividen tiempo con días de consola entre partidas reales. Dividir solo el tiempo de partidas reales.
7. (probable) lib/stats.ts:169-172, screens/stats/GameLevel.svelte:71, screens/Evo.svelte:61 — lo mismo en titleStats.avg y la «Media» de Evo.
8. screens/stats/Dias.svelte:39-43 — las lunas salen de G.free (excluye días libres sin saldar de una racha rota) y goalTrack.tokens sí los cuenta: Días e Inicio no cuadran. Usar G.tokens.
9. components/WeekNew.svelte:23 y screens/StatsWeek.svelte:85 — W.range.to - 864e5 con cambio de hora cae en el sábado 23:00 («al 28 mar»). Usar addDays(to,-1) o equivalente por calendario.
10. screens/Year.svelte:22-23 — horas truncadas y minutos redondeados por separado: «5 h 60 min». Redondear minutos totales primero.
11. screens/stats/CatLevel.svelte:84 — «3 h 60». Igual.
12. screens/stats/Dias.svelte:44,101 — goalTxt omite «min»: «Hoy 1 h 15 de 1 h 30». Usar fmtGoal/fmtMin de readfmt.
13. screens/StatsWeek.svelte:125,137,164,185 — «esta semana», «que la semana pasada», «Nada esta semana», «Terminado esta semana» al ver semanas antiguas (weekOff<0). Usar textos según la semana mostrada.
14. StatsWeek.svelte:69-74 — el efecto lee W (cambia cada 20 s) y pide weekAchievements al backend cada 20 s. Depender de from/to primitivos.
15. lib/readgoals.ts:169 addSpan — fin del día con el desfase del inicio: el domingo del cambio de hora de marzo, 7-8 h cuenta para el sábado. fin = dayStart(d+1).
16. lib/stats.ts:376 playYears — usa p[1] en vez de p[1]-1 (al revés que catYears): crea un año vacío. Corregir.
17. screens/stats/GameLevel.svelte:76 — fecha de terminado anterior a la primera partida: «tras 0 días, desde <fecha posterior>». Ocultar la frase en ese caso.
18. ReadRings.svelte:83,113 — usedFree incluye días libres extra (bonus) y saldados: «Vuelve el …» puede dar la fecha de uno extra. Filtrar !f.bonus como spent.
19. lib/readgoals.ts:551-552 — readDetail cuenta días cumplidos del mes/año con la meta de hoy, no con el historial. Pasar el historial y usar goalAt.
20. lib/milista.svelte.ts:417 y lib/format.ts:61 — fechas sin año: un juego de 2019 sale «5 mar». Añadir el año si no es el actual.
21. Mejora: WeekNew.svelte:49 — el botón «Más tarde» marca la semana como vista para siempre. Renómbralo «Cerrar».
22. Mejora: screens/stats/CatLevel.svelte:35,114-138 — la Clasificación es siempre «desde siempre» aunque LB/RB cambien el periodo de los chips. Rotúlala «Desde siempre» de forma visible (no la filtres).

## Ajustes, logros, partidas y conexiones

1. lib/pair.svelte.ts:39-43 — el aviso de emparejamiento aprueba con una sola A en cuanto aparece (y va antes que el teclado en pantalla: una A pensada para otra cosa da acceso). Ignorar A durante ~1 s tras aparecer el aviso y enseñarlo visualmente (p. ej. el botón se activa tras ese segundo) en PairRequest.svelte.
2. lib/nintendo.svelte.ts:95-98 + src-tauri/src/nintendo/login.rs:59-98 — al cerrar la ventana de inicio de sesión sin terminar nunca llega nintendo-login-result y busy se queda en 'login' para siempre. Emitir ok:false cuando se destruye la ventana (en Rust) y que A con busy==='login' lo reinicie (en TS).
3. nintendo.svelte.ts:197-211 — durante la importación no se ve que trabaja; B la cierra; al terminar se vuelve a llamar popOverlay() y se cierra también Ajustes. Ignorar B con ni.busy, enseñar que trabaja, pop solo si app.overlay==='ntimport'.
4. nintendo.svelte.ts:90-93 — con la cuenta conectada, una A la desconecta y borra permisos. Confirmar pulsando otra vez.
5. screens/AchievementsModal.svelte:207-219 + achievements.svelte.ts:81-82 — sin estado de carga ni error: sale «Sin logros» o «Todo conseguido 100 %» mientras carga o si falla. Estado de carga y de error.
6. achievements.svelte.ts:47,156-167 — revealedSecrets no se vacía al cambiar de juego. Vaciar al abrir el modal de otro juego.
7. screens/AchievementsHub.svelte:149 — si falla el resumen general sale «Aún no hay logros registrados». Estado de error (si el reintento necesita controller, solo el mensaje y apúntalo).
8. lib/sgdb.svelte.ts:264-290,320-331 — (probable) carrera: abrir selector del juego A, B, abrir el de B mientras busca → enlaza B con el juego de A. Guardar id y número de sesión al abrir y cortar si cambian.
9. sgdb.svelte.ts:400-411 — X quita el grafismo elegido sin confirmar. Confirmar pulsando otra vez.
10. lib/saves.svelte.ts:350 — cualquier fallo en «Dónde guarda» dice «No se pudo restaurar la partida». Mensaje por acción.
11. saves.svelte.ts:361-376 — importación armada solo 3,5 s; datos clave solo en un aviso de 4,2 s; pasado el plazo vuelve a abrir el selector; una copia de otro juego se importa sin confirmar. Mantener armada hasta mover o B, con los datos visibles, y confirmación explícita si es de otro juego o si lo local es más reciente.
12. saves.svelte.ts:517-525 — X quita una ubicación añadida sin confirmar y el error dice «No se pudo quitar la partida». Confirmar y texto correcto.
13. (probable) saves.svelte.ts:306 — si saves_info falla tras pulsar B, popOverlay cierra el panel de debajo. Pop solo si overlay==='saves'.
14. devices.svelte.ts:33, connections.svelte.ts:48, usepc.svelte.ts:35, updater.svelte.ts:11, sgdb.svelte.ts:98 — cada uno con su errText y errores del backend en bruto («tcp connect error… os error 10060»). Usar toastErr/errMessage de errtext.ts (amplíalo si falta traducir errores de red típicos, con test en tests/errtext.test.ts).
15. phrases.svelte.ts:118-126 — grade() avanza tras el await: doble pulsación puntúa dos veces y se salta una frase. Bandera de ocupado.
16. phrases.svelte.ts:109-116,162 — el audio sigue al cerrar Frases. pause al cerrar.
17. (probable) usepc.svelte.ts:110 — caducidad comparando expiresMs del otro PC con el reloj local. Plazo relativo (inicio local + duración).
18. usepc.svelte.ts:179-181 + components/UseOtherPc.svelte:53-68 — A envía la solicitud sin señal; si no responde no pasa nada visible. «Pidiendo…» en la fila.
19. usepc.svelte.ts:97-107 — si falla la espera de aprobación, el intervalo de 500 ms sigue. clearInterval.
20. connections.svelte.ts:52-60,147 — «pulsa otra vez» de quitar dispositivo / olvidar credenciales no se desarma al moverse. Si el desarme necesita controller, haz que la confirmación caduque al cambiar la fila enfocada desde aquí si puedes; si no, apúntalo.
21. (probable) connections.svelte.ts:292-303 — newTicket sin protección: varias Y seguidas y respuestas desordenadas enseñan un QR ya sustituido. Número de secuencia.
22. (probable) components/AddDevice.svelte:14-17,74 — si qrSvg falla se queda en «Preparando el billete…». Enseñar el error y el billete escrito.
23. release.svelte.ts:69-82,88-90,100 — X borra la fecha sin confirmar; doble A guarda dos veces y hace popOverlay dos veces (cierra Ajustes del juego). Bandera de ocupado, pop solo si overlay==='release', confirmar el borrado.
24. gameset.svelte.ts:131-164 — «Copiar aquí» sin protección hasta asignar copying.id (doble A abre dos diálogos); error con String(e). Bandera de ocupado y toastErr.
25. components/AudioMenu.svelte:38-40 — (probable) desplegable sin altura máxima; con muchas salidas se sale de 720 px. max-height y overflow:auto, con el foco haciendo scrollIntoView.

## Menú sobre el juego, lector y tablet

1. quickmenu/QuickMenu.svelte:95-98,366 — con una hoja abierta, pickSpatial cuenta las baldosas de detrás (invisibles); abajo desde «Borrar» en Capturas salta a una baldosa oculta y A la activa (incluso «Cerrar juego»). Si sheet !== null, buscar solo dentro de la hoja.
2. QuickMenu.svelte:415-418,438 — syncIfOpen en cada focus llama onOpenState: cierra la hoja, resetea foco, vuelve a pedir logros y ejecuta flushPendingTrash (se pierde el deshacer). Resincronizar solo si cambió gen y no vaciar borrados ahí; añadir .catch.
3. lib/remote/core.ts:190-196 — al reenviar el buzón, cualquier error no de red (429,5xx,426,401) se trata como rechazo y el cambio se borra. Borrar solo ante 4xx de validación (400/409/422…); el resto se reintenta.
4. reader/Reader.svelte:96-102 — llamadas del hook por WS sin tiempo límite y sin rechazar al caer la conexión. Rechazar hookCalls pendientes en onState(false) y timeout.
5. Reader.svelte:422-428 + ws.ts:50-51 — send descarta sin avisar: Anki queda en «Enviando…», guardar y «conocida» enseñan éxito sin enviar. send devuelve boolean; si falla, avisar y no aplicar cambio optimista ni dejar cargas colgadas.
6. Reader.svelte:236-247 — ankiResult se ignora si el modal está cerrado o es de otra línea (error perdido, contadores sin subir). Mostrarlo como aviso y actualizar sentCount/inAnki igualmente.
7. Reader.svelte:412-414 (pasado en ~629) — «Grabar» en el modal de Anki usa current.id en vez de ankiFor.lineId.
8. Reader.svelte:164-183 — en hello (cambio de juego) reiniciar ankiFor=null, sending=false, rec idle.
9. (probable) hook/App.svelte:149-181 con Reader.svelte:181 — HookPanel lee gameId una vez; si cambia el juego con el panel abierto guarda en el juego anterior. Cerrar o remontar HookPanel en hello/bye.
10. reader/reader.css:206-211 — traducción en una línea con nowrap+ellipsis; las largas no se leen. Permitir varias líneas (altura variable, con máximo razonable y scroll).
11. mobile/src/lib/store.svelte.ts:216-223 — sync no comprueba que la fuente sigue siendo la misma antes de apply, y `if (this.syncing) return` impide sincronizar al conectar a otro PC. Guardar src, descartar respuestas viejas y permitir el sync nuevo.
12. mobile/src/lib/cache.ts:59 y lib/remote/core.ts:58 — caché con IP:puerto como clave; al cambiar de IP la caché se pierde. Usar el id del PC (con migración/lectura de la clave vieja si es sencillo).
13. (probable) lib/remote/core.ts:132-135 — con isLive() true las lecturas esperan hasta 60 s antes de la caché. Timeout corto (~8 s) para lecturas y luego caché.
14. (probable) reader/Glossary.svelte:85-89,189 — Esc cierra aunque se esté escribiendo la nota y la nota solo se guarda en blur. Guardar en onDestroy y que Esc dentro del textarea solo quite el foco.
15. Reader.svelte:434 — onKeyDown no tiene en cuenta gOpen/sOpen: T, E, A actúan debajo del glosario. Añadirlos a la condición.
16. QuickMenu.svelte:229-232 — getGameAchievements sin catch («Cargando…» eterno) y respuesta tardía de otro juego pisa. catch → [] y comprobar id.
17. quickmenu/TileShots.svelte:30-37 — no marca miniaturas pedidas: cada respuesta relanza todas las que faltan. Marcar antes de pedir; catch.
18. TileShots.svelte:112 — la hoja solo enseña 6 capturas; enseñar todas con desplazamiento (el foco del mando debe hacer scrollIntoView).
19. QuickMenu.svelte:216-221 — deshacer borrado mete la captura arriba y selShotIdx=0; restaurar en su posición (por índice o por fecha).
20. QuickMenu.svelte:162-167,193-196 — si quickmenu_close o close_game fallan, rechazo sin manejar y el menú no se cierra. try/finally y aviso.
21. quickmenu/TileExit.svelte:17 — «Cerrar juego» mata el juego con una sola A. Pedir confirmación pulsando otra vez (mira cómo se hace en src/lib/confirm.ts y úsalo si encaja; texto «Pulsa otra vez para cerrar el juego»), que se desarme al mover el foco.
22. mobile/src/components/Img.svelte:29,36 — sin conexión agota rutas y no reintenta al reconectar. Reiniciar cuando app.offline pase a false.
23. (probable) mobile/src/screens/Viewer.svelte:123,152-161,178 — dos deslizamientos rápidos en la penúltima pasan del final → pantalla negra. Ignorar pasos durante la animación y acotar i.
24. mobile/src/screens/Viewer.svelte:176 — al rotar con zoom no se reajusta el desplazamiento: llamar clampPan() en onResize.
25. mobile/src/App.svelte:60-64 con screens/Connect.svelte:75 — atrás de Android en Conexión cierra la app y no cancela la solicitud en el PC. Que atrás cancele (cancelPair) y vuelva al paso anterior.
26. mobile/src/App.svelte:114-122 + screens/Detail.svelte:100,109 — dos botones llevan a la ruta «evo» que solo dice «próximamente». Ocúltalos.
27. mobile/src/tablet.ts:63,98 — fetch de /session y /close sin tiempo límite. AbortSignal.timeout razonable.
28. Objetivos táctiles <44 px en mobile/src/app.css (.seg:102 32px, .chip:106 32px, .crumb .back:63 28px, .round:116 40px) y mobile/src/screens/Shots.svelte:55 .mini 28px. Llévalos a 44 px de zona táctil (puede ser con padding o pseudo-elemento sin agrandar el dibujo).
29. lib/remote/dialog.ts:2-3 — en la tablet open/save devuelven null sin avisar. Que avisen (mira cómo se muestran avisos/toasts en la tablet) con «Esto solo se puede hacer en el PC».
30. reader/HookPanel.svelte:27-29 — Esc cierra el panel aunque se escriba en sus campos; solo quitar el foco. hook/App.svelte:152-184 — si se cierra antes de registrar oyentes, quedan colgados: comprobar un flag de destruido tras cada await y desregistrar.
31. reader/Glossary.svelte:29-32 — temporizador de búsqueda sin cancelar al cerrar.
