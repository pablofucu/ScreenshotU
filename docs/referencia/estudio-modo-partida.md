# Estudio: qué ayuda de verdad a que el juego tenga el PC entero

Investigación previa de la rama **MP** (plan `docs/planes/juego-primero.md`, parte B), hecha el 6-dic-2026 sin
jugar: fuentes publicadas más lo que se ve en este PC con el juego cerrado. Las cifras de ganancia son de otros
equipos; aquí se confirman con `scripts/medir-partida.ps1` (AES-3, AES-9 y MP-2).

## Conclusión corta

1. **Lo que más se nota es la memoria, no la CPU.** Con 16 GB y 8 GB de VRAM, el juego sufre cuando se queda sin
   sitio (tirones, 1 % bajos que caen), no porque otro le quite un núcleo. Un 5800X de 16 hilos casi nunca va
   justo de CPU. Lo que libera RAM y VRAM de verdad es **parar o cerrar** a quien la ocupa; subir la prioridad
   ayuda poco.
2. **En este PC, lo que más ocupa con el juego cerrado** (6-dic, 2,5 GB libres de 16 GB *sin juego*):
   | Programa | RAM privada | VRAM | Qué hacer |
   | --- | --- | --- | --- |
   | Emulador de Android (`qemu-system-x86_64`, del SDK) | 4,5 GB | mucha | Cerrar (la persona lo marca) |
   | Claude (escritorio) | 3,1 GB | 0,1 GB | Bajar; cerrar solo si se marca |
   | Brave (17 procesos) | 1,7 GB | 0,3 GB | Bajar o pausar |
   | WebView2 de otras apps | 1,3 GB | 0,4 GB | Según la app |
   | node (11) | 0,8 GB | — | Bajar (servidores de desarrollo) |
   | Steam (`steamwebhelper`) | 0,7 GB | — | Intocable (lanzador) |
   | Telegram, WhatsApp | 0,6 + 0,2 GB | — | Pausar |
   | Wallpaper Engine | 0,6 GB | 0,6 GB | **Detener con su propia orden** |
   Solo el emulador y Wallpaper Engine ya suman más de 5 GB de RAM y casi 1 GB de VRAM: con el juego abierto,
   ese es el margen que hay que ganar.
3. **Wallpaper Engine ya se pausa solo** con un juego a pantalla completa (`playbackfullscreen = pause`), pero en
   pausa **guarda su RAM y su VRAM** (`pausevram = False`). Tiene una orden documentada para detenerse y soltarlo
   todo: `wallpaper64.exe -control stop`, y `-control play` para volver. Además, con el juego en la pantalla
   virtual del streaming no está claro que detecte la pantalla completa. Es la primera acción que vale la pena.
4. **El Modo Juego de Windows está apagado** (`AutoGameModeEnabled = 0`). Las pruebas publicadas dan +0–3 % de
   FPS medio, pero **mejoras grandes en los 1 % bajos cuando hay programas abiertos detrás** (Forza Horizon 5 con
   Edge y Discord abiertos, 16 GB: 48 → 71 FPS en 1 % bajos). Es justo el caso de este PC. Es un ajuste del sistema:
   se le propone a la persona, no lo toca la app.

## Técnica por técnica

| Técnica | Qué se gana (fuentes) | Permisos | Riesgo | Veredicto |
| --- | --- | --- | --- | --- |
| Detener Wallpaper Engine (`-control stop`) | Medido el 6-dic: 543 → 22 MB de RAM, 600 MB menos de VRAM en la tarjeta | Usuario | Ninguno: es su propia orden | **Sí, lo primero** |
| Cerrar programas marcados (cierre amable `WM_CLOSE`) | Toda su RAM y VRAM | Usuario | Perder trabajo sin guardar si se mata; con `WM_CLOSE` el programa pregunta | Sí, solo los marcados |
| Pausar procesos (suspenderlos) | CPU a 0; con recorte, su RAM queda libre para el juego | Usuario (mismo usuario) | Conexiones que caducan (chats, voz), bloqueos si el pausado tiene algo que otro espera | Solo una lista de programas probados; nunca voz ni audio |
| Recortar memoria (`EmptyWorkingSet`) a los pausados o bajados | Libera RAM física al momento | Usuario | Si el programa sigue activo, la vuelve a pedir (fallos de página, más disco) | Solo **junto con pausar**; por sí solo, casi placebo |
| Prioridad de CPU del juego | 0 % de media; algo en 1 % bajos si hay CPU ocupada detrás | Usuario | `HIGH` o tiempo real pueden ahogar audio y entrada | `ABOVE_NORMAL`, no `HIGH` |
| Bajar la prioridad de los de fondo y EcoQoS | Poco en un 5800X; algo de calor y consumo | Usuario (`PROCESS_SET_INFORMATION`) | EcoQoS baja la frecuencia de ese proceso: nunca a nada que el juego use | Sí, barato y reversible |
| Prioridad de GPU (`D3DKMTSetProcessSchedulingPriorityClass`) | Sin datos publicados; la programación de GPU por hardware está **activada** aquí (`HwSchMode = 2`) | Usuario para `HIGH` (sin documentar); `REALTIME` no | Poco con `HIGH` | Experimento medido, no por defecto |
| Vaciar la lista «standby» (estilo ISLC) | Discutido: arreglaba un fallo antiguo de Windows 10; hoy Windows la reutiliza solo | **Administrador** | Se pierde la caché de disco (cargas más lentas) | **No**, salvo que una medida lo pida |
| Modo Juego de Windows | +0–3 % medio, 1 % bajos mucho mejores con programas detrás | Ajuste del sistema | Algún caso aislado con más tirones | Proponerlo a la persona |
| «No molestar» al jugar | Sin avisos encima del juego | Ajuste de Windows (Sistema > Notificaciones) | — | Proponerlo; no hay API pública para activarlo |

### VRAM: lo que hace Windows por su cuenta

Con WDDM 2, cada proceso tiene un **presupuesto de VRAM** que Windows reparte, y la aplicación en primer plano
recibe más. Cuando no cabe todo, Windows pasa a la memoria del sistema lo de los procesos de fondo antes que lo
del juego. Así que la VRAM de los de fondo solo estorba de verdad cuando la tarjeta va llena. Con 8 GB y juegos
actuales pasa a menudo, y entonces el juego tiene tirones mientras Windows mueve memoria. Ni la app ni nadie
puede quitarle VRAM a otro proceso: se libera cerrándolo o con su propia orden, como la de Wallpaper Engine.
Que un proceso pausado suelte antes su VRAM no está documentado; hay que medirlo.

Ojo al medir: el contador `\GPU Process Memory(*)\Dedicated Usage` de cada proceso **no es fiable** para `dwm`,
el overlay de NVIDIA ni el emulador: suma más que la VRAM total de la tarjeta (5 GB de `dwm` con 3,5 GB
ocupados en total). Para decidir vale el total de la tarjeta (`\GPU Adapter Memory`), que es el que usa el
medidor para el sistema.

## Cosas de este PC que conviene saber

- Programación de GPU por hardware: **activada**.
- Archivo de paginación fijo: 16 GB en C: y 2,9 GB en D:. Bien para 16 GB de RAM; no se toca.
- Captura en segundo plano de la Xbox Game Bar: desactivada (`HistoricalCaptureEnabled = 0`). La captura
  bajo demanda sí está activa, pero no consume si no se usa.
- El overlay de NVIDIA sale con mucha VRAM en el contador de cada proceso, pero ese dato no es fiable (ver
  arriba). Si se usa la grabación instantánea de NVIDIA, sí ocupa VRAM; es un ajuste de la persona.

## Qué cambia en el plan

- **Paso 0 del motor: Wallpaper Engine.** Antes que la maquinaria general de pausar procesos, `-control stop` al
  empezar y `-control play` al acabar (solo si estaba en marcha). Gana casi 1 GB sin ningún riesgo.
- Prioridad del juego: **`ABOVE_NORMAL`**, no `HIGH`.
- El recorte de memoria va **solo con la pausa**, nunca a programas que siguen activos.
- La lista de «pausar» empieza vacía salvo programas probados (Telegram, WhatsApp y navegadores sin
  audio). Discord y cualquier cosa con voz, audio o streaming, nunca.
- **El emulador de Android** es el caso típico de «cerrar»: 4,5 GB. Se sugiere en Ajustes («cerrar al jugar»),
  pero lo marca la persona.
- La prioridad de GPU queda como experimento con medida (MP-2), no por defecto.
- En Ajustes, una sección «Windows» que **enseña** el estado del Modo Juego y de «No molestar» y enlaza a su
  pantalla de ajustes, sin cambiarlos.

## Fuentes

- Microsoft Learn: *SetProcessInformation* (EcoQoS con `PROCESS_SET_INFORMATION` sobre otro proceso),
  *Quality of Service*, *Residency* de Direct3D 12 y *Process residency budgets* de WDDM 2 (presupuesto de VRAM,
  más para el primer plano), *D3DKMTSetProcessSchedulingPriorityClass*.
- Wallpaper Engine, ayuda oficial: *Performance issues with certain games* («Stop (free memory)») y
  *Command Line Controls* (`-control pause|stop|play`).
- Pruebas del Modo Juego: XDA Developers (nov-2025, +2,7–3,3 %), iGeeksBlog/windows-betriebssystem.com
  (16 GB, Forza Horizon 5 con programas detrás: 1 % bajos 48 → 71), pchardwarepro (resumen de varias pruebas).
- Prioridad de CPU: Tier1Settings (jul-2026) y otros; coinciden en que no sube la media y solo suaviza con CPU
  ocupada detrás.
