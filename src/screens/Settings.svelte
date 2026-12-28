<script lang="ts">
  import { untrack } from 'svelte';
  import { app } from '../lib/store.svelte';
  import { variablesCSS } from '../lib/atmos';
  import {
    closeSettings, dropRestore, popSubmenu, rowHasArrows, secRows, setNav, setSection, settingsAct, settingSections, type SettingId,
  } from '../lib/controller.svelte';
  import { ic, SET_ICON } from '../lib/icons';
  import { controlOf, groupOf, iconOf, layoutRows, scrollToRow } from '../lib/settingsmeta';
  import SettingPreview from '../components/settings/SettingPreview.svelte';
  import { comboLabel, hotkeyLabel, mouseLabel } from '../lib/learn.svelte';
  import { sg, sgdbKeyLabel } from '../lib/sgdb.svelte';
  import { igdbIdLabel, igdbSecretLabel } from '../lib/releases.svelte';
  import { nt, nintendoInit, nintendoStateLabel, minLabel } from '../lib/nintendo.svelte';
  import { al, albumAccountRow, albumAutoRow, albumInit, albumKeyRow, albumNowRow } from '../lib/album.svelte';
  import { libraryScanLabel, ludusaviLabel } from '../lib/saves.svelte';
  import { lb } from '../lib/library.svelte';
  import { isReadingId, readingRow } from '../lib/reading.svelte';
  import { updateRow } from '../lib/updater.svelte';
  import { closeWizard, connRow, disarmConnections, connView, isConnId } from '../lib/connections.svelte';
  import AddDevice from '../components/AddDevice.svelte';
  import { devicesRow, disarmDevices, isDevicesId } from '../lib/devices.svelte';
  import { gameModeInit, gameModeRow, isGameModeId } from '../lib/gamemode.svelte';
  import { fgGlobal, fgGlobalInit, fgSettingRow, isFgSettingId } from '../lib/framegen.svelte';
  import { closeDiagnosticsPanel, closeGlobalOsk, closeLightbarPanel, closeNetworkPanel, closeNexusPanel, closeNexusWizard, closeNintendoPanel, closeProfileEditor, closeSensationsLab, isNexusSettingId, nexusInit, nexusSettingRow, nx } from '../lib/nexus.svelte';
  import NexusHub from '../components/NexusHub.svelte';
  import GlobalOsk from '../components/GlobalOsk.svelte';
  import Learn from '../components/Learn.svelte';
  import Hints from '../components/Hints.svelte';
  import { makeMoved } from '../lib/pointer';
  import { endpoint } from '../lib/remote/config';
  import { lastSyncLabel, remoteStatus } from '../lib/remote/status.svelte';
  import { clientMode } from '../lib/ipc';
  import { padSpeakerStatus } from '../lib/padSpeaker';

  const yn = (b: boolean) => (b ? 'Sí' : 'No');
  let padSpeakerName = $state<string | null>(null);
  $effect(() => {
    void padSpeakerStatus().then((n) => { padSpeakerName = n; });
  });

  /** Contenido de cada fila (etiqueta, valor y ayuda). Se evalúa al pintar: depende del estado vivo de la app. */
  type Row = { l: string; v: string; d: string };
  const ROWS: Partial<Record<SettingId, () => Row>> = {
    root: () => ({ l: 'Carpeta de la biblioteca', v: lb.info?.dir || 'Sin elegir', d: 'Todo lo del visor está en esta carpeta: Capturas (una subcarpeta por plataforma y otra por juego), Partidas, Grafismos, Glosario, Diccionarios, la base de datos y los ajustes. Copiarla es una copia completa. Pulsa A para moverla a otra carpeta u otro disco: se copia entera y la anterior se queda donde está.' }),
    rescan: () => ({ l: 'Volver a escanear la biblioteca', v: '', d: 'Vuelve a leer todas las carpetas: capturas nuevas, juegos añadidos a mano y grafismos cambiados.' }),
    addgame: () => ({ l: 'Añadir juego…', v: '', d: 'Añade un ejecutable, un emulador con su ROM, una carpeta de juegos o solo una carpeta de capturas.' }),
    hidden: () => ({ l: 'Juegos ocultos', v: app.lib.hidden.length ? `${app.lib.hidden.length}` : 'Ninguno', d: 'Lista de juegos ocultos desde su ficha (Y → Ocultar juego) para volver a mostrarlos. Sus archivos no se tocan.' }),
    showhidden: () => ({ l: 'Mostrar ocultos (atenuados)', v: yn(app.config.showHidden), d: 'Enseña los juegos ocultos en las listas, atenuados y con una marca, en vez de quitarlos.' }),
    theme: () => ({ l: 'Tema', v: app.config.theme === 'dark' ? 'Noche ahumada' : 'Claro', d: 'Claro o Noche ahumada (oscuro). Cambia toda la interfaz a la vez; el color de cada sección y de cada juego se mantiene.' }),
    motion: () => ({ l: 'Transiciones', v: app.config.motionStyle === 'burbuja' ? 'Cristal líquido' : 'Doble onda', d: 'Doble onda prismática (doble anillo luminoso y chispas de cristal) o Cristal líquido (ola ancha envolvente). Ambas usan abanico elástico, vuelo compartido y primer estallido con la forma de lo pulsado.' }),
    view: () => ({ l: 'Vista de títulos', v: app.config.titlesView === 'grid' ? 'Cuadrícula' : 'Carrusel', d: 'Cuadrícula paginada de 5×2 o carrusel con la portada enfocada en grande. También se cambia con Y en la lista.' }),
    shotsview: () => ({ l: 'Cuadrícula de capturas', v: app.config.shotsView === 'days' ? 'Agrupada por días' : 'Continua', d: 'Agrupada por días pone una cabecera por día (con lo que jugaste ese día) y una línea de tiempo por meses; LT/RT saltan de día. Solo con orden por fecha. También se cambia con el botón View.' }),
    shotsorder: () => ({ l: 'Orden de las capturas', v: app.config.shotsOrder === 'oldest' ? 'Más antiguas primero' : 'Más recientes primero', d: 'Orden con el que se abre cualquier lista de capturas: la de un juego, una saga, las favoritas o las agrupadas por días. Si un juego tiene su propio orden (Y en su lista de capturas), ese manda en ese juego.' }),
    collstyle: () => ({ l: 'Estilo de las colecciones', v: app.config.collectionsStyle === 'multi' ? 'Multicolor armonizada' : 'Aurora', d: 'Cómo se ve la pestaña de cada colección. Aurora: la pestaña lleva el color de la colección y por dentro flotan manchas difuminadas con los colores de las portadas. Multicolor armonizada: un degradado con los colores de las portadas. En los dos, los colores se igualan en luz e intensidad para que combinen.' }),
    uihaptics: () => {
      const m = app.config.uiHaptics ?? 'normal';
      const v = m === 'off' ? 'Desactivada' : m === 'soft' ? 'Suave' : 'Normal';
      return {
        l: 'Vibración háptica en interfaz',
        v,
        d: 'Pulsos táctiles en el mando al moverte por menús, llegar a topes, confirmar, lanzar juegos, desbloquear logros o cambiar de perfil.',
      };
    },
    padspeaker: () => {
      const on = app.config.padSpeaker ?? true;
      const extra = on ? (padSpeakerName ? 'USB detectado' : 'Sin altavoz · solo vibración') : '';
      return {
        l: 'Avisos por altavoz del mando',
        v: extra ? `Sí · ${extra}` : yn(on),
        d: 'Reproduce avisos puntuales (capturas, grabación de frases, logros, racha, cambio de perfil y menú rápido) solo por el altavoz integrado del mando (USB). Si estás por Bluetooth o sin altavoz en el mando, nunca suena por la salida principal y queda solo la vibración.',
      };
    },
    sound: () => ({ l: 'Sonido de navegación', v: yn(app.config.sound), d: 'Pequeños sonidos al moverte por los menús y al confirmar en la salida principal.' }),
    fullscreen: () => ({ l: 'Pantalla completa (F11)', v: yn(app.fullscreen), d: 'La interfaz se diseña a 1280×720 y se escala para llenar la pantalla.' }),
    monitor: () => ({ l: 'Monitor del visor', v: app.monitorLabel || '…', d: 'Pulsa A o ‹ › para llevar el visor a otro monitor; se abre ahí la próxima vez. Los juegos se lanzan en el monitor donde esté el visor: si no es el principal de Windows, pasa a serlo mientras dura la partida (también para el escalado de Magpie) y al salir se restaura.' }),
    audioout: () => {
      const cur = app.audioOutputs.find((o) => o.default);
      return { l: 'Salida de audio', v: cur ? cur.name : app.audioOutputs.length ? 'Sin salida' : 'No disponible', d: 'Dispositivo de reproducción de Windows (altavoces, auriculares, monitor…). Pulsa A o ‹ › para pasar al siguiente: es el mismo cambio que en Configuración › Sonido, así que también afecta a los demás programas. En la barra superior hay un icono para elegir uno concreto.' };
    },
    audiocombo: () => ({ l: 'Cambiar audio con el mando', v: comboLabel(app.config.audioCombo), d: 'Pulsa A y luego el botón o la combinación (Xbox/XInput). Pasa a la siguiente salida de audio aunque estés en el juego; el mando vibra tantos pulsos como la posición de la salida elegida (1 la primera, 2 la segunda…) y sale un cartel con su nombre. ‹ › recorre combinaciones de serie o lo desactiva. Con el visor delante no actúa.' }),
    audiohotkey: () => ({ l: 'Cambiar audio con el teclado', v: hotkeyLabel(app.config.audioHotkey), d: 'Atajo global (funciona con el juego delante) que pasa a la siguiente salida de audio. Pulsa A y luego la tecla o combinación (p. ej. Ctrl+Alt+A). ‹ › recorre algunas de serie. Si otro programa ya la usa, te avisa y se queda la anterior.' }),
    combo: () => ({ l: 'Capturar con el mando', v: comboLabel(app.config.captureCombo), d: 'Pulsa A y luego el botón o la combinación que quieras en el mando (Xbox/XInput, incluido el botón Xbox y los gatillos). ‹ › recorre combinaciones de serie o lo desactiva. Con el visor delante no captura.' }),
    mouse: () => ({ l: 'Capturar con el ratón', v: mouseLabel(app.config.captureMouse), d: 'Pulsa A (o haz clic) y luego el botón central o uno lateral del ratón. El juego sigue recibiendo el clic. ‹ › lo cambia o lo desactiva.' }),
    hotkey: () => ({ l: 'Capturar con el teclado', v: hotkeyLabel(app.config.captureHotkey), d: 'Pulsa A y luego la tecla o combinación (p. ej. Ctrl+F12). Funciona aunque el visor esté minimizado; si otro programa ya la usa, te avisa y se queda la anterior.' }),
    qmkey: () => ({ l: 'Abrir el menú con el teclado', v: hotkeyLabel(app.config.overlayHotkey), d: 'Atajo global (funciona con el juego delante). Pulsa A y luego la tecla. Con DS4Windows: asigna el botón del mando (p. ej. el de silencio) a una tecla que no uses, como F24; si el botón solo admite F1–F12, usa una que el juego no use, por ejemplo F6. Púlsalo aquí. ‹ › recorre algunas de serie.' }),
    qmpad: () => ({ l: 'Abrir el menú con el mando', v: comboLabel(app.config.overlayCombo), d: 'Pulsa A y luego el botón o la combinación (XInput, incluido el botón Xbox). Ojo: si la Xbox Game Bar o Steam usan el botón Xbox, desactívalo allí. No puede compartir botones con la combinación de captura ni con la de audio. ‹ › recorre las de serie.' }),
    qmmouse: () => ({ l: 'Abrir el menú con el ratón', v: mouseLabel(app.config.overlayMouse), d: 'Un botón del ratón (central o lateral). No puede ser el mismo que el de captura.' }),
    qmhold: () => ({ l: 'Mantener el atajo para forzar el cierre', v: app.config.overlayHoldForce ? `Sí · ${String(app.config.overlayHoldMs / 1000).replace('.', ',')} s` : 'No', d: 'Mantener cualquiera de los tres atajos cierra el juego a la fuerza, se abra o no el menú (sirve en pantalla completa exclusiva, donde el menú no se ve). Con el menú visible sale una barra que se llena; sin él, el mando da toques cada vez más seguidos y una vibración larga al cerrar. Una pulsación corta en exclusiva solo da dos toques de aviso.' }),
    qmpause: () => ({ l: 'Pausar el juego con el menú abierto', v: yn(app.config.overlayPause), d: 'Congela el juego mientras el menú está abierto (no recibe el mando ni sigue la partida). Desactívalo para juegos en línea o con antitrampas.' }),
    magpiebackend: () => {
      const ext = app.config.magpieBackend === 'external';
      const s = app.magpieStatus;
      const cunny = !s?.exe ? '' : s.cunny ? ' Modelos CuNNy2 listos (recomendado para novelas visuales).' : ' Sin CuNNy2: usará Anime4K.';
      const conflict = !ext && s?.externalRunning
        ? ' Aviso: hay un Magpie.exe externo abierto en segundo plano y chocará con el sidecar; ciérralo desde la bandeja y quítalo del inicio de Windows.'
        : '';
      return {
        l: 'Motor de escalado',
        v: ext ? 'Externo · Magpie.exe' : s?.externalRunning ? 'Integrado · Choque externo' : 'Integrado · VisorMagpie',
        d: ext
          ? 'Modo de respaldo: delega el escalado en un Magpie.exe externo, escribe su config.json y lo reinicia cuando cambia el perfil.' + cunny
          : 'Por defecto: Visor escala el juego en vivo con el núcleo integrado de Magpie, sin reiniciar procesos ni tocar config.json (solo pide permiso si el juego corre elevado).' + cunny + conflict,
      };
    },
    magpie: () => ({ l: 'Capturas de juegos escalados', v: app.config.captureMagpie === 'source' ? 'Imagen original' : 'Imagen escalada', d: 'Si Magpie está escalando el juego, guarda lo que ves (escalada) o la imagen original del juego, sin escalar. Si Magpie no deja capturar su ventana, se guarda la original.' }),
    magpieexe: () => {
      const s = app.magpieStatus;
      const ext = app.config.magpieBackend === 'external';
      if (!ext) {
        const v = app.config.magpieExe
          ? app.config.magpieExe.split(/[\\/]/).slice(-2).join('\\')
          : s?.exe ? 'Auto · Solo en respaldo' : 'Sin ruta · Integrado no compilado';
        return {
          l: 'Magpie.exe de respaldo',
          v,
          d: 'Opcional mientras uses «Integrado · VisorMagpie». Pulsa A para señalar un Magpie.exe externo de respaldo; ‹ › vuelve a detección automática.' + (s?.exe ? ` Motor activo detectado: ${s.exe.split(/[\\/]/).slice(-2).join('\\')}.` : ' Aviso: no se encontró VisorMagpie.exe.'),
        };
      }
      const v = !s ? 'Buscando…' : !s.exe ? 'No encontrado' : (app.config.magpieExe ? '' : 'Auto · ') + s.exe.split(/[\\/]/).slice(-2).join('\\');
      const extra = !s?.exe ? '' : s.cunny ? ' Tiene los modelos CuNNy2 (los mejores para novelas visuales).' : ' No tiene los modelos CuNNy2: se usará Anime4K.';
      return { l: 'Programa Magpie (respaldo)', v, d: 'Modo externo activo: mide la ventana al lanzar el juego, elige 2x o 4x y reinicia Magpie.exe con su perfil nuevo (pide administrador cuando cambia algo). Pulsa A para elegir Magpie.exe a mano; ‹ › vuelve a buscarlo solo.' + extra };
    },
    capsound: () => ({ l: 'Sonido al capturar', v: yn(app.config.captureSound), d: 'Suena un aviso corto cada vez que se guarda una captura.' }),
    caponly: () => ({ l: 'Capturar solo en juegos', v: yn(app.config.captureOnlyGames), d: 'Solo se captura con un juego abierto desde el visor, una ventana de un juego conocido o una ventana a pantalla completa. En el escritorio u otras aplicaciones no se hace la captura.' }),
    cappeek: () => ({ l: 'Miniatura al capturar', v: yn(app.config.capturePeek), d: 'Enseña la captura en pequeño, un segundo y medio, en la esquina superior derecha del juego. No sale en las capturas ni recibe clics. No se ve sobre juegos en pantalla completa exclusiva (sí en ventana o sin bordes).' }),
    caprumble: () => ({ l: 'Vibración al capturar', v: yn(app.config.captureRumble), d: 'Al capturar con el mando, vibra un instante el mando que hizo la combinación. El mando no se bloquea: el juego lo sigue recibiendo igual.' }),
    backup: () => ({ l: 'Crear copia de seguridad…', v: app.backupBusy ? 'Creando…' : '', d: 'Guarda en un .zip (nombre visor-copia-AAAA-MM-DD.zip) tu base de datos (favoritas, juegos, horas y partidas, estados, preferencias, sagas, novelas y glosario) y la configuración. Te pide dónde guardarlo.' }),
    backupmedia: () => ({ l: 'Incluir medios del glosario', v: yn(app.backupMedia), d: 'Añade a la copia la carpeta Glosario (capturas y audio de las frases guardadas). Puede hacerla bastante más grande. Las capturas de tus juegos y las partidas no se incluyen: para una copia completa, copia la carpeta de la biblioteca.' }),
    restore: () => ({ l: app.restoreReady ? 'Pulsa A otra vez para restaurar' : 'Restaurar copia de seguridad…', v: app.restoreReady, d: 'Elige un .zip creado aquí. Se comprueba que es válido y que no es de una versión más nueva; después, con A otra vez, el visor se reinicia y la sustituye. Tu base actual se guarda antes como visor.db.antes-de-restaurar (y config.json.antes-de-restaurar). Los medios del glosario se mezclan con los que ya tengas.' }),
    oncursor: () => ({ l: 'Abrir en el monitor del cursor', v: yn(app.config.openOnCursor), d: 'Al arrancar, el visor se abre en el monitor donde está el cursor (normalmente el del icono que pulsaste). Si está en No, se abre en el último monitor usado.' }),
    autobackup: () => ({ l: 'Copia automática', v: yn(app.config.autoBackup), d: 'Al arrancar, si la última copia automática tiene 7 días o más, guarda la base de datos en la carpeta «Copias de la base» de la biblioteca (visor-AAAA-MM-DD.db) y conserva las 5 últimas.' }),
    savesauto: () => ({ l: 'Copiar partidas al cerrar el juego', v: yn(app.config.savesAuto), d: 'Al cerrar un juego lanzado desde el visor, guarda en un .zip sus partidas si cambiaron desde la última copia. Se conservan las 10 últimas automáticas de cada juego; las manuales no se borran. Las ubicaciones de cada juego se revisan en su ficha (Y › Partidas guardadas).' }),
    savesprelaunch: () => ({ l: 'Sincronizar partidas antes de jugar', v: yn(app.config.savesPrelaunchSync), d: 'En un PC cliente, comprueba si hay una partida más reciente en el PC principal antes de abrir el juego. Si lo desactivas, el juego abre al instante con tu partida local y puedes sincronizar al cerrar o manualmente cuando quieras.' }),
    playtime_suspend: () => ({
      l: 'Descontar suspensión y reposo',
      v: yn(app.config.playtimeIgnoreSuspend),
      d: 'Si el PC, portátil o tablet entra en suspensión o hibernación con un juego abierto, el tiempo dormido no se suma como horas jugadas y la sesión se divide al reanudar. Se aplica a la siguiente partida.',
    }),
    playtime_idle: () => ({
      l: 'Pausar tras inactividad',
      v: app.config.playtimeIdleMinutes > 0 ? `${app.config.playtimeIdleMinutes} min` : 'No pausar',
      d: 'Deja de contar horas si no hay entrada de teclado, ratón o mando durante el tiempo indicado (útil en portátil y tablet al dejar el juego abierto). Se aplica a la siguiente partida.',
    }),
    inputmouse: () => ({ l: 'Contar ratón en las estadísticas', v: yn(app.config.inputMouse), d: 'Durante las partidas lanzadas desde el visor cuenta clics, muescas de rueda y distancia del cursor, solo con el juego delante. Se ve en Estadísticas de juego › Periféricos. Se aplica a la siguiente partida.' }),
    inputkeys: () => ({ l: 'Contar teclado en las estadísticas', v: yn(app.config.inputKeys), d: 'Cuenta cuántas teclas se pulsan, nunca cuáles, y solo con el juego delante. Algunos antivirus pueden avisar porque lee el teclado en segundo plano; por eso está desactivado de serie. Se aplica a la siguiente partida.' }),
    ludusavi: () => ({ l: 'Base de partidas de Ludusavi', v: ludusaviLabel(), d: 'Base libre de PCGamingWiki y Ludusavi con dónde guarda sus partidas cada juego. Pulsa A para descargarla o actualizarla (unos 18 MB). Para novelas visuales y juegos que no aparecen se usan además reglas por motor (Ren’Py, RPG Maker, KiriKiri, Unity, Unreal…).' }),
    savesscan: () => ({ l: 'Analizar toda la biblioteca', v: libraryScanLabel(), d: 'Aplica las nuevas reglas de detección a todos los juegos de PC ya en la biblioteca, hace copia inicial a los que aún no tenían y busca carpetas modificadas en sus últimas partidas registradas para proponer sugerencias en 1 clic.' }),
    liststalled: () => ({ l: 'Avisar de juegos parados', v: yn(app.config.listStalled), d: 'Al arrancar, revisa los juegos en «Jugando» que llevan tiempo sin jugarse y te pregunta qué hacer con ellos (una sola tarjeta para todos). «Jugar» cuenta como la última partida registrada o, si el juego no tiene partidas, su captura más reciente.' }),
    liststalleddays: () => ({ l: 'Días sin jugar', v: `${app.config.listStalledDays} días`, d: 'Un juego en «Jugando» se considera parado cuando pasan estos días sin jugarlo (de 7 a 180). Pulsa ‹ › para cambiarlo de uno en uno, o A para sumar una semana.' }),
    liststalledact: () => ({ l: 'Qué hacer con ellos', v: app.config.listStalledAction === 'pending' ? 'Pasar a Pendiente' : app.config.listStalledAction === 'dropped' ? 'Pasar a Abandonado' : 'Preguntar', d: 'Preguntar enseña una tarjeta al arrancar con Pendiente, Abandonado o Dejarlo para cada juego; «Dejarlo» no se vuelve a preguntar hasta que lo juegues otra vez. Las otras opciones los cambian solas y avisan con un mensaje.' }),
    listautoplay: () => ({ l: 'Pasar solo a Jugando', v: yn(app.config.listAutoPlay), d: 'Cuando lanzas desde el visor un juego marcado como Pendiente, pasa solo a Jugando. Los juegos de Switch jugados en la consola (con la cuenta de Nintendo) también entran solos en Jugando.' }),
    update: () => updateRow(),
    tabpc: () => ({ l: 'PC conectado', v: endpoint()?.name ?? '—', d: `La tablet muestra la biblioteca de este PC (${endpoint()?.base.replace(/^https?:\/\//, '') ?? 'sin dirección'}). Todo lo que ves viene de allí; los últimos datos se guardan para consultarlos aunque el PC esté apagado.` }),
    tabstate: () => ({ l: 'Estado', v: remoteStatus.online ? 'Conectado' : 'Sin conexión', d: remoteStatus.online ? 'El PC responde: los cambios se guardan al momento.' : `El PC no responde. Ves los datos guardados${lastSyncLabel() ? ` a las ${lastSyncLabel()}` : ''}; los cambios sencillos (favoritas, estados, colecciones…) se envían solos cuando vuelva${remoteStatus.pending ? ` (${remoteStatus.pending} pendientes)` : ''}.` }),
    tabdisc: () => ({ l: 'Desconectar', v: '', d: 'Olvida este PC y vuelve a la pantalla de conexión para elegir otro o escribir de nuevo la dirección y el código.' }),
    bgstart: () => ({ l: 'Iniciar con Windows', v: yn(app.config.startWithWindows), d: 'Abre el visor en segundo plano al iniciar sesión en Windows (solo el icono junto al reloj, sin ventana), así los atajos de captura y la tablet funcionan sin abrir nada. Con esto activado, cerrar el visor lo deja siempre en la bandeja; «Salir» del icono lo cierra del todo.' }),
    bgtray: () => ({ l: 'Al cerrar, seguir en la bandeja', v: yn(app.config.keepInTray), d: 'Si está en Sí, al cerrar el visor (botón Salir de Inicio, Alt+F4 o la barra de tareas) se queda en segundo plano con un icono junto al reloj, y los atajos de captura siguen funcionando. Con el icono se vuelve a abrir (clic o doble clic) o se sale del todo (clic derecho › Salir). «Salir de la aplicación» cierra siempre del todo.' }),
    minimize: () => ({ l: 'Minimizar', v: '', d: 'Deja el visor en la barra de tareas sin cerrarlo. Sin ningún juego abierto, el botón del menú rápido (mando, teclado o ratón) también lo minimiza y lo vuelve a traer al monitor donde esté el ratón.' }),
    quit: () => ({ l: 'Salir de la aplicación', v: '', d: 'Cierra el visor del todo, también el icono de la bandeja. Las capturas con el atajo dejan de funcionar hasta que lo vuelvas a abrir.' }),
    sgdbkey: () => ({ l: 'Clave de API', v: sgdbKeyLabel(), d: 'Clave gratuita de steamgriddb.com (inicia sesión → Preferencias → API). Pulsa A para escribirla o pegarla con Ctrl+V.' }),
    igdbid: () => ({ l: 'IGDB · Client ID (Twitch)', v: igdbIdLabel(), d: 'Opcional. Crea una app gratuita en dev.twitch.tv/console para mostrar eventos (Nintendo Direct, TGA, Summer Game Fest…) y juegos de consola en el calendario de lanzamientos.' }),
    igdbsecret: () => ({ l: 'IGDB · Client Secret (Twitch)', v: igdbSecretLabel(), d: 'Opcional. Se genera junto al Client ID en dev.twitch.tv/console. VNDB y Steam funcionan sin necesidad de ninguna clave.' }),
    sgdbauto: () => ({ l: 'Descargar grafismos que falten', v: yn(app.config.sgdbAuto), d: 'Al escanear, busca cada juego por su nombre y descarga la portada, el hero y el logo que falten. Se guardan en la carpeta Grafismos de la biblioteca: la carpeta de capturas del juego no se toca y sus grafismos propios siempre ganan.' }),
    sgdbnow: () => ({ l: 'Buscar ahora los que faltan', v: sg.status, d: 'Vuelve a buscar los grafismos que faltan en todos los juegos, también en los que ya se revisaron antes.' }),
    ntaccount: () => ({ l: 'Cuenta de Nintendo', v: nintendoStateLabel(), d: (nt.error ? `${nt.error.replace(/\.$/, '')}. ` : '') + (nt.connected ? 'Cuenta conectada: el visor baja el historial de juego de tu Switch cada 30 minutos (solo lectura). Pulsa A para desconectarla: se borran los permisos guardados en este PC y los tiempos ya descargados se quedan.' : 'Pulsa A para iniciar sesión en tu cuenta de Nintendo en una ventana propia. El visor solo lee el historial de juego; tu contraseña no pasa por la app.') }),
    ntmin: () => ({ l: 'Mínimo para importar un juego', v: minLabel(app.config.nintendoMinMinutes ?? 60), d: 'Los juegos de la consola con menos tiempo que este no se ofrecen al importar (las demos nunca). ‹ › lo cambia; con «Todos» se ofrece todo lo que tenga algo de tiempo. Los que ya tienen ficha siempre se enlazan.' }),
    ntimport: () => ({ l: 'Importar juegos ahora', v: nt.busy === 'import' ? 'Descargando…' : nt.pending ? `${nt.pending} nuevos` : '', d: 'Baja ya el historial de la consola y cuenta cuántos juegos hay por importar. Las fichas nuevas solo se crean en la categoría Switch; ninguna otra categoría se toca.' }),
    ntalbum: () => albumAccountRow(),
    ntalbumkey: () => albumKeyRow(),
    ntalbumauto: () => albumAutoRow(),
    ntalbumnow: () => albumNowRow(),
    sgdbgame: () => ({ l: 'Cambiar grafismos de un juego…', v: '', d: 'Elige otra portada, hero o logo de SteamGridDB o una imagen del PC (View) para un juego, o corrige el juego que se encontró si no era el bueno.' }),
    // Submenús
    sub_vistas: () => ({
      l: 'Vistas y galerías',
      v: `${app.config.titlesView === 'grid' ? 'Cuadrícula' : 'Carrusel'} · ${app.config.collectionsStyle === 'multi' ? 'Multicolor' : 'Aurora'}`,
      d: 'Configura cómo se muestran tus juegos, colecciones y capturas de pantalla.',
    }),
    sub_sgdb: () => ({
      l: 'Grafismos (SteamGridDB)',
      v: app.config.sgdbKey ? 'Conectado' : 'Sin clave',
      d: 'Descarga y personaliza portadas, fondos (hero) y logos automáticamente o por juego.',
    }),
    sub_audio: () => {
      const cur = app.audioOutputs.find((o) => o.default);
      return {
        l: 'Audio del sistema',
        v: cur ? cur.name : 'Sin salida',
        d: 'Selecciona la salida de audio de Windows y define atajos para alternar entre altavoces y auriculares.',
      };
    },
    sub_milista: () => ({
      l: 'Mi lista',
      v: `Auto: ${yn(app.config.listAutoPlay)} · ${app.config.listStalled ? `${app.config.listStalledDays} d` : 'Sin avisos'}`,
      d: 'Automatiza el paso a «Jugando» y recibe avisos cuando llevas tiempo sin tocar un título.',
    }),
    sub_goals: () => {
      const n = [app.config.goalVn, app.config.goalJvn, app.config.goalPc, app.config.goalSwitch].filter((m) => m > 0).length;
      return { l: 'Metas diarias', v: `${n} ${n === 1 ? 'activa' : 'activas'}`, d: 'Fija objetivos diarios de tiempo de juego o lectura por categoría.' };
    },
    sub_input: () => ({
      l: 'Tiempo jugado y entrada',
      v: app.config.playtimeIdleMinutes > 0 ? `Pausa ${app.config.playtimeIdleMinutes} min` : app.config.playtimeIgnoreSuspend ? 'Sin suspensión' : 'Sin límite',
      d: 'Evita contar horas con el dispositivo suspendido o inactivo, y elige si se registran los contadores de ratón y teclado.',
    }),
    sub_saves: () => ({
      l: 'Partidas guardadas (Ludusavi)',
      v: `Auto: ${yn(app.config.savesAuto)}`,
      d: 'Gestiona el respaldo automático de partidas al cerrar cada juego y la base de rutas de Ludusavi.',
    }),
    sub_backup: () => ({
      l: 'Copias de seguridad del visor',
      v: app.config.autoBackup ? 'Auto cada 7 d' : 'Manual',
      d: 'Exporta, programa o restaura respaldos completos de la base de datos y configuración de Visor.',
    }),
    sub_qm_shortcuts: () => ({
      l: 'Atajos de apertura',
      v: [comboLabel(app.config.overlayCombo) !== 'Desactivado' ? 'Mando' : '', hotkeyLabel(app.config.overlayHotkey) !== 'Desactivado' ? 'Teclado' : '', mouseLabel(app.config.overlayMouse) !== 'Desactivado' ? 'Ratón' : ''].filter(Boolean).join(' · ') || 'Sin atajos',
      d: 'Configura con qué botones abrir el Menú rápido superpuesto mientras juegas.',
    }),
    sub_cap_shortcuts: () => ({
      l: 'Atajos de captura',
      v: [comboLabel(app.config.captureCombo) !== 'Desactivado' ? 'Mando' : '', hotkeyLabel(app.config.captureHotkey) !== 'Desactivado' ? 'Teclado' : '', mouseLabel(app.config.captureMouse) !== 'Desactivado' ? 'Ratón' : ''].filter(Boolean).join(' · ') || 'Sin atajos',
      d: 'Define los atajos globales para tomar capturas con mando, teclado o ratón.',
    }),
    sub_nx_light: () => ({
      l: 'Luz y sensaciones',
      v: 'DualSense / DS4',
      d: 'Ajusta la barra de luz, los gatillos adaptativos, la vibración y el Audio Haptics.',
    }),
    sub_nx_profiles: () => ({
      l: 'Perfiles y controles avanzados',
      v: 'Editor · Táctil · OSK',
      d: 'Crea remapeos, curvas, macros, gestos en el panel táctil y abre el teclado en pantalla.',
    }),
    sub_nx_hidhide: () => ({
      l: 'Ocultación y Steam Input',
      v: nx.drivers?.hidHideInstalled ? 'HidHide OK' : 'Sin instalar',
      d: 'Evita la doble entrada ocultando mandos físicos con HidHide y resuelve conflictos con Steam Input.',
    }),
    sub_nx_diag: () => ({
      l: 'Diagnóstico y reparación',
      v: 'Pruebas · Reinicio · Logs',
      d: 'Herramientas avanzadas para comprobar latencia, lecturas en vivo, copias y reparar servicios del motor.',
    }),
    sub_gm_config: () => ({
      l: 'Configurar Modo partida',
      v: `Prioridad · ${Object.keys(app.config.gameMode?.rules ?? {}).length} apps`,
      d: 'Ajusta prioridad de CPU, Wallpaper Engine, apps en segundo plano y accesos a Windows.',
    }),
    sub_gm_apps: () => ({
      l: 'Programas en segundo plano',
      v: `${Object.keys(app.config.gameMode?.rules ?? {}).length} configuradas`,
      d: 'Elige qué aplicaciones abiertas bajar de prioridad, pausar o cerrar al empezar a jugar.',
    }),
    sub_fg: () => ({
      l: 'Frame Generation',
      v: `${fgGlobal.hw?.primaryGpu ? fgGlobal.hw.primaryGpu.name.replace(/^NVIDIA GeForce |^AMD Radeon /, '') : 'GPU'} · ${fgGlobal.packages?.optiscaler ? 'OptiScaler' : 'Paquetes'}`,
      d: 'Gestiona Lossless Scaling, OptiScaler y comprueba la compatibilidad de tu hardware.',
    }),
    sub_fg_ls: () => ({
      l: 'Lossless Scaling',
      v: fgSettingRow('fg_lsexe').v,
      d: 'Ruta del programa, tarea sin avisos UAC y restauración de configuración.',
    }),
    sub_fg_opti: () => ({
      l: 'OptiScaler',
      v: fgGlobal.packages?.optiscaler ? fgGlobal.packages.optiscaler.version : 'Sin descargar',
      d: 'Descarga y actualiza OptiScaler, OptiPatcher y la base de compatibilidad por juego.',
    }),
    sub_magpie: () => ({
      l: 'Escalado con Magpie',
      v: app.config.magpieBackend === 'external'
        ? (app.magpieStatus?.exe ? 'Externo' : 'Sin Magpie.exe')
        : (app.magpieStatus?.exe ? 'Integrado' : 'Sin sidecar'),
      d: 'Elige entre el motor integrado (por defecto) o Magpie.exe externo, y cómo se guardan las capturas escaladas.',
    }),
    sub_deepseek: () => {
      const prov = app.config.aiProvider || 'gemini';
      const bothKeys = !!app.config.geminiKey && !!app.config.deepseekKey;
      if (prov === 'deepseek') {
        return {
          l: 'Traducción con IA',
          v: app.config.deepseekKey
            ? `DeepSeek · ${app.config.deepseekModel || 'deepseek-chat'}${bothKeys ? ' · 2 claves' : ''}`
            : 'DeepSeek · Sin clave',
          d: 'Configura Gemini (gratuito con cambio automático) y DeepSeek para el gráfico de traducción v2 al pulsar T. Ambas claves se guardan por separado.',
        };
      }
      return {
        l: 'Traducción con IA',
        v: app.config.geminiKey
          ? `Gemini · ${app.config.geminiModel || 'gemini-3.8-flash'}${bothKeys ? ' · 2 claves' : ''}`
          : 'Gemini · Sin clave',
        d: 'Configura tu clave gratuita de Gemini (Google AI Studio) y DeepSeek. Ambas claves se guardan por separado al cambiar de proveedor.',
      };
    },
    sub_anki: () => ({
      l: 'Anki y Mazos',
      v: `${app.config.ankiDeckWords || 'Japonés::Vocabulario'} · ${app.config.ankiDeckSentences || app.config.ankiDeck || 'Japonés::Frases'}`,
      d: 'Cola offline de tarjetas (Vocabulario con Click Card y Frases con Gráfico v2) y sincronización silenciosa con AnkiWeb al cerrar la novela.',
    }),
    sub_anki_map: () => ({
      l: 'Asignación de campos',
      v: 'Campos personalizados',
      d: 'Asigna cada dato de Visor al campo correspondiente de tu tipo de nota personalizado.',
    }),
    sub_conn_devs: () => {
      const n = connView.list.filter((d) => !d.revoked).length;
      return {
        l: 'Dispositivos vinculados',
        v: `${n} ${n === 1 ? 'dispositivo' : 'dispositivos'}`,
        d: 'Añade nuevos equipos mediante PIN o código QR, renómbralos o revoca su acceso.',
      };
    },
    sub_conn_net: () => ({
      l: 'Red avanzada',
      v: `Puerto ${connView.info?.port ?? 4888}`,
      d: 'Consulta las direcciones IP detectadas y cambia el puerto de conexión.',
    }),
    sub_conn_apollo: () => ({
      l: 'Servidor de streaming (Apollo)',
      v: connView.apollo?.installed ? 'Configurado' : connView.apollo?.found ? 'Sin configurar' : 'No encontrado',
      d: 'Vincula Apollo para emparejar Moonlight automáticamente y lanzar el «Juego actual» en remoto.',
    }),
    sub_nintendo: () => ({
      l: 'Nintendo Switch',
      v: `${nt.connected ? 'Cuenta OK' : 'Sin cuenta'} · ${al.st.connected ? 'Álbum OK' : 'Álbum'}`,
      d: 'Importa tu historial de tiempo de juego y descarga capturas desde el álbum de Switch 2.',
    }),
  };

  function row(id: SettingId): Row {
    if (isReadingId(id)) return readingRow(id);
    if (isConnId(id)) return connRow(id);
    if (isDevicesId(id)) return devicesRow(id);
    if (isGameModeId(id)) return gameModeRow(id);
    if (isFgSettingId(id)) return fgSettingRow(id);
    if (isNexusSettingId(id)) return nexusSettingRow(id);
    return ROWS[id]?.() ?? { l: '', v: '', d: '' };
  }

  $effect(() => { if (!clientMode) { void nintendoInit(); void albumInit(); gameModeInit(); fgGlobalInit(); } nexusInit(); });
  const sections = $derived(settingSections());
  const sec = $derived(sections[app.setSec] ?? sections[0]);
  const sub = $derived(setNav.subStack.at(-1));
  const rows = $derived(secRows().map((id) => ({ id, ...row(id) })));
  const focused = $derived(rows[app.setRow]);
  // Al cerrar Ajustes con un asistente abierto, se cierra también.
  $effect(() => () => { if (connView.wizard) closeWizard(); if (nx.wizardOpen) closeNexusWizard(); if (nx.panelOpen) closeNexusPanel(); if (nx.lightbarOpen) closeLightbarPanel(); if (nx.sensationsOpen) closeSensationsLab(); if (nx.editorOpen) closeProfileEditor(); if (nx.nintendoOpen) closeNintendoPanel(); if (nx.networkOpen) closeNetworkPanel(); if (nx.diagnosticsOpen) closeDiagnosticsPanel(); if (nx.globalOskOpen) closeGlobalOsk(); });
  // Un «pulsa otra vez» armado se desarma al cambiar de fila o de sección.
  $effect(() => { void app.setRow; void app.setSec; untrack(() => { disarmConnections(); disarmDevices(); }); });

  // Cómo se enseña cada fila: grupo, icono y control (settingsmeta.ts).
  const view = $derived(rows.map((r) => ({ ...r, g: groupOf(r.id), icon: iconOf(r.id), ctl: controlOf(r.id, r.v, rowHasArrows(r.id)) })));
  const fctl = $derived(view[app.setRow]);

  // Lista con desplazamiento por píxeles: los títulos de grupo miden distinto que las filas.
  const RH = 56, HH = 36, VIEW = 516;
  const L = $derived(layoutRows(view.map((r) => r.g), RH, HH));
  let off = $state(0);
  let prevSec = -1;
  let prevSubDepth = 0;
  const maxOff = () => Math.max(0, L.total - VIEW);
  const setOff = (o: number) => { off = Math.max(0, Math.min(maxOff(), Math.round(o))); };
  $effect(() => {
    const s = app.setSec;
    const d = setNav.subStack.length;
    const i = app.setRow;
    let curOff = untrack(() => off);
    if (s !== prevSec || d !== prevSubDepth) { prevSec = s; prevSubDepth = d; curOff = 0; }
    const y = L.y[i];
    if (y === undefined) { if (untrack(() => off) !== 0) off = 0; return; }
    const first = i === 0 || view[i - 1]?.g !== view[i]?.g;
    // 16 px de aire bajo la fila enfocada para que el degradado de abajo no tape su anillo.
    const o = Math.min(maxOff(), scrollToRow(curOff, y, RH - 4 + 16, first && view[i].g ? HH : 0, VIEW, L.total + 16));
    if (o !== untrack(() => off)) off = o;
  });

  const vars = (s: { h1: number; h2: number }) => Object.entries(variablesCSS(s.h1, s.h2)).map(([k, v]) => `${k}:${v}`).join(';');
  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.sliders);
  const dark = $derived(app.config.theme === 'dark');
  const aLabel = $derived(!fctl || setNav.zone === 'menu' ? 'Entrar' : fctl.ctl.kind === 'switch' || fctl.ctl.kind === 'cycle' || fctl.ctl.kind === 'seg' ? 'Cambiar' : fctl.ctl.kind === 'action' ? fctl.ctl.label : 'Abrir');

  // Rueda: se acumula y se avanza de fila en fila (las ruedas suaves y los touchpads disparan muchos eventos).
  let acc = 0;
  function wheel(e: WheelEvent) {
    if (L.total <= VIEW) return;
    e.preventDefault();
    const px = e.deltaMode === 1 ? e.deltaY * RH : e.deltaMode === 2 ? e.deltaY * VIEW : e.deltaY;
    acc += px;
    const steps = Math.trunc(acc / RH);
    if (steps) { acc -= steps * RH; setOff(off + steps * RH); }
  }

  // Arrastre con cualquier puntero (dedo, lápiz o ratón: Artemis entrega los toques de varias maneras). Se sigue con
  // escuchas en window, sin depender de la captura de puntero, que falla con toques inyectados.
  const activeTracks = new Set<() => void>();
  $effect(() => () => { for (const stop of activeTracks) stop(); activeTracks.clear(); });
  function track(id: number, onMove: (e: PointerEvent) => void, onEnd?: () => void) {
    const mv = (e: PointerEvent) => { if (e.pointerId === id) onMove(e); };
    const stop = () => {
      window.removeEventListener('pointermove', mv);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', up);
      activeTracks.delete(stop);
    };
    const up = (e: PointerEvent) => {
      if (e.pointerId !== id) return;
      stop();
      onEnd?.();
    };
    activeTracks.add(stop);
    window.addEventListener('pointermove', mv);
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', up);
  }

  // Arrastrar la lista (un toque sin mover sigue siendo un clic). El escenario está escalado: se pasa a px del lienzo.
  const stageScale = (el: HTMLElement) => el.getBoundingClientRect().height / el.offsetHeight || 1;
  let swallow = false;
  function rowsDown(e: PointerEvent) {
    if (L.total <= VIEW || (e.pointerType === 'mouse' && e.button !== 0)) return;
    const k = stageScale(e.currentTarget as HTMLElement);
    const y0 = e.clientY, off0 = off;
    let movedPx = false;
    track(e.pointerId, (ev) => {
      const dy = (y0 - ev.clientY) / k;
      if (!movedPx && Math.abs(dy) < 8) return;
      movedPx = true;
      setOff(off0 + dy);
    }, () => { if (movedPx) { swallow = true; setTimeout(() => (swallow = false), 0); } });
  }
  function rowsClick(e: MouseEvent) { if (swallow) { e.stopPropagation(); e.preventDefault(); } }

  // Barra lateral: tocar o arrastrar para moverse por la lista.
  function barSet(el: HTMLElement, y: number) {
    const r = el.getBoundingClientRect();
    const f = Math.max(0, Math.min(1, (y - r.top) / r.height));
    setOff(f * L.total - VIEW / 2);
  }
  function barDown(e: PointerEvent) {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    e.preventDefault();
    const el = e.currentTarget as HTMLElement;
    barSet(el, e.clientY);
    track(e.pointerId, (ev) => barSet(el, ev.clientY));
  }

  const moved = makeMoved();
  function hover(e: MouseEvent, i: number) {
    if (moved(e)) { if (app.setRow !== i) dropRestore(); app.setRow = i; setNav.zone = 'body'; }
  }
  /** ‹ › con el ratón o el dedo: cambian el valor sincronizando el foco y la vista previa. */
  function arrow(e: MouseEvent, i: number, id: SettingId, d: number) {
    e.stopPropagation();
    if (app.setRow !== i) dropRestore();
    app.setRow = i;
    setNav.zone = 'body';
    settingsAct(id, d);
  }
</script>

<div class="scrim st-scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) closeSettings(); }}>
  <div class="st-wrap" class:menu={setNav.zone === 'menu'} style={vars(sec)}>
    <div class="glass st-rail">
      <div class="face">
        <span class="st-mslide" style="transform:translateY({app.setSec * 58}px)" aria-hidden="true"></span>
        <div class="st-mwrap">
          {#each sections as s, k (s.name)}
            <button type="button" class="st-mrow" class:on={app.setSec === k} style={vars(s)} onclick={() => { setSection(k); setNav.zone = 'menu'; }}>
              <span class="st-sq">{@html I(s.icon)}</span>
              <span class="st-mn">{s.rail}</span>
            </button>
          {/each}
        </div>
      </div>
    </div>

    <div class="glass st-body">
      <div class="face">
        <div class="st-head">
          {#if sub}
            <button type="button" class="st-back" onclick={popSubmenu} title="Volver">{@html I('chevL')}</button>
          {:else}
            <span class="st-head-dot"></span>
          {/if}
          <h3>{sub ? sub.title : sec.name}</h3>
          <small>{rows.length} {rows.length === 1 ? 'ajuste' : 'ajustes'}</small>
        </div>
        <div class="st-rows-wrap">
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="st-rows" style="height:{VIEW}px" onwheel={wheel} onpointerdown={rowsDown} onclickcapture={rowsClick}>
            <div class="st-track" style="transform:translateY({-off}px)">
              {#if fctl}
                <span class="st-rslide" class:on={setNav.zone === 'body'} class:danger={fctl.ctl.kind === 'action' && fctl.ctl.danger && fctl.ctl.label === 'Pulsa otra vez'} style="transform:translateY({L.y[app.setRow]}px)"></span>
              {/if}
              <div class="st-rwrap">
                {#each L.heads as h (h.y)}<div class="st-grp" style="top:{h.y}px">{h.g}</div>{/each}
                {#each view as r, i (r.id)}
                  {@const c = r.ctl}
                  <button type="button" class="st-row" class:f={app.setRow === i && setNav.zone === 'body'} class:cur={app.setRow === i} style="top:{L.y[i]}px"
                    onclick={() => { if (app.setRow !== i) dropRestore(); app.setRow = i; setNav.zone = 'body'; settingsAct(r.id, 0); }} onmousemove={(e) => hover(e, i)}>
                    <span class="si">{@html I(r.icon)}</span>
                    <span class="sl">{r.l}</span>
                    {#if c.kind === 'seg'}
                      <span class="seg"><span class:on={!dark}>{@html I('sun')}Claro</span><span class:on={dark}>{@html I('moon')}Noche ahumada</span></span>
                    {:else if c.kind === 'switch'}
                      {#if c.extra}<span class="sv">{c.extra}</span>{/if}
                      <span class="sw" class:on={c.on}><i></i></span>
                    {:else if c.kind === 'cycle'}
                      <span class="cyc">
                        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                        <span class="sarr" onclick={(e) => arrow(e, i, r.id, -1)}>{@html I('chevL')}</span>
                        <span class="sv">{c.v}</span>
                        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                        <span class="sarr" onclick={(e) => arrow(e, i, r.id, 1)}>{@html I('chevR')}</span>
                      </span>
                    {:else if c.kind === 'action'}
                      {#if c.v}<span class="sv">{c.v}</span>{/if}
                      <span class="act" class:danger={c.danger} class:dis={c.disabled}>{c.label}</span>
                    {:else if c.kind === 'go'}
                      {#if c.v}<span class="sv">{c.v}</span>{/if}<span class="chev">{@html I('chevR')}</span>
                    {:else}
                      <span class="sv">{c.v}</span>
                    {/if}
                  </button>
                {/each}
              </div>
              <div style="height:{L.total}px"></div>
            </div>
          </div>
          {#if L.total > VIEW}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div class="st-scroll" style="height:{VIEW}px" onpointerdown={barDown}><i style="height:{(VIEW / L.total) * 100}%;top:{(off / L.total) * 100}%"></i></div>
            <div class="st-fade" class:hid={off >= maxOff()}></div>
          {/if}
        </div>
      </div>
    </div>

    <div class="glass st-prev">
      <div class="face">
        {#if fctl}
          <SettingPreview id={fctl.id} label={fctl.l} value={fctl.v} desc={fctl.d} ctl={fctl.ctl} secName={sub ? sub.title : sec.name} zone={setNav.zone} />
        {/if}
      </div>
    </div>
  </div>
  {#if nx.wizardOpen || nx.panelOpen || nx.lightbarOpen || nx.sensationsOpen || nx.editorOpen || nx.nintendoOpen || nx.networkOpen || nx.diagnosticsOpen}<NexusHub />{:else if nx.globalOskOpen}<GlobalOsk />{:else if connView.wizard}<AddDevice />{:else}<Hints list={[['LB/RB', 'Sección', 'rb'], ['A', aLabel, 'a'], ['B', setNav.subStack.length ? 'Volver' : setNav.zone === 'body' ? 'Menú' : 'Cerrar', 'b']]} />{/if}
  {#if app.learn}<Learn />{/if}
</div>

<style>
  .st-scrim { background: var(--scrim); }
  .st-wrap { position: absolute; inset: 0; }
  .st-rail { left: 48px; top: 24px; width: 120px; height: 620px; --r: 32px; cursor: default; }
  .st-body { left: 184px; top: 24px; width: 568px; height: 620px; --r: 32px; cursor: default; }
  .st-prev { left: 768px; top: 24px; width: 464px; height: 620px; --r: 32px; cursor: default; }
  .st-rail .face, .st-body .face, .st-prev .face { background: var(--face-hi); color: var(--ink); display: flex; flex-direction: column; position: relative; }
  .st-rail .face { padding: 12px 9px; }
  .st-body .face { padding: 20px 22px 0 18px; }
  .st-prev .face { padding: 20px 22px; }

  /* Riel compacto de secciones + Cápsula viva: 8×54px + 7×4px = 460px dentro de 596px (.face). */
  .st-mslide {
    position: absolute; left: 9px; right: 9px; top: 12px; height: 54px; z-index: 0;
    border-radius: 15px;
    background: color-mix(in srgb, var(--v1) 14%, var(--glass-chip));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--v1) 25%, transparent);
    pointer-events: none;
    transition: transform 250ms var(--e-bounce);
  }
  .st-mslide::before {
    content: ""; position: absolute; left: 5px; top: 50%; width: 4px; height: 22px;
    transform: translateY(-50%); border-radius: 4px; background: var(--gv);
    transition: opacity 180ms var(--e-soft);
  }
  .st-wrap.menu .st-mslide {
    background: linear-gradient(180deg, rgba(255, 255, 255, .24), rgba(255, 255, 255, 0) 58%), var(--gf);
    box-shadow: inset 0 1.5px 0 rgba(255, 255, 255, .65), 0 10px 22px -7px color-mix(in srgb, var(--f1) 68%, transparent), 0 2px 6px rgba(0, 0, 0, .14);
  }
  .st-wrap.menu .st-mslide::before { opacity: 0; }
  .st-mwrap { position: relative; z-index: 1; display: flex; flex-direction: column; }
  .st-mrow {
    position: relative; flex: none; height: 54px; margin-bottom: 4px; padding: 0 4px;
    display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 3px;
    border: 0; border-radius: 15px; background: transparent; font: inherit; color: var(--ink-2); cursor: pointer;
  }
  .st-mrow:last-child { margin-bottom: 0; }
  .st-sq {
    width: 26px; height: 26px; border-radius: 9px; flex: none; display: grid; place-items: center;
    color: var(--on); background: var(--gv);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, .45), 0 3px 8px color-mix(in srgb, var(--v1) 32%, transparent);
    transform: scale(1);
    transition: transform 240ms var(--e-bounce), opacity 180ms;
  }
  .st-sq :global(svg) { width: 15px; height: 15px; filter: drop-shadow(0 1px 1.5px rgba(0, 0, 0, .28)); }
  .st-mrow:not(.on) .st-sq { opacity: .88; }
  .st-mrow:not(.on):hover { color: var(--ink); }
  .st-mrow:not(.on):hover .st-sq { opacity: 1; transform: scale(1.05); }
  .st-mn { font-size: var(--t-xs); line-height: 1.1; font-weight: 800; white-space: nowrap; max-width: 100%; overflow: hidden; text-overflow: ellipsis; }
  .st-mrow.on { color: var(--ink); }
  .st-wrap.menu .st-mrow.on { color: var(--on); text-shadow: 0 1px 2px rgba(0, 0, 0, .18); }
  .st-wrap.menu .st-mrow.on .st-sq {
    background: rgba(255, 255, 255, .22);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, .45);
    transform: scale(1.08);
  }

  /* Lista */
  .st-head { display: flex; align-items: center; gap: 10px; margin: 0 4px 10px; }
  .st-head-dot { width: 10px; height: 10px; border-radius: 50%; background: var(--gv); box-shadow: 0 0 0 3px color-mix(in srgb, var(--v1) 22%, transparent); flex: none; }
  .st-back { width: 32px; height: 32px; border-radius: 50%; border: 0; display: grid; place-items: center; background: var(--glass-chip); color: var(--ink); box-shadow: inset 0 0 0 1px var(--line); cursor: pointer; flex: none; transition: transform var(--d-1), background var(--d-1); }
  .st-back:hover { background: var(--gf); color: var(--on); transform: scale(1.06); }
  .st-back :global(svg) { width: 18px; height: 18px; }
  .st-head h3 { margin: 0; font-size: var(--t-2xl); font-weight: 800; color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .st-head small { margin-left: auto; font-size: 12px; font-weight: 800; color: var(--ink-2); background: var(--glass-in); padding: 4px 10px; border-radius: 999px; }
  .st-rows-wrap { position: relative; }
  .st-rows { position: relative; overflow: hidden; touch-action: none; margin: -6px -10px 0; padding: 6px 10px 0; box-sizing: content-box; }
  .st-track { position: relative; transition: transform var(--d-2) var(--e-soft); }
  .st-rwrap { position: absolute; inset: 0; z-index: 1; }
  .st-grp { position: absolute; left: 6px; right: 6px; height: 36px; display: flex; align-items: center; gap: var(--s-2); padding-top: 6px; box-sizing: border-box; font-size: var(--t-s); font-weight: 800; letter-spacing: .04em; text-transform: uppercase; color: var(--ink-2); }
  .st-grp::after { content: ''; flex: 1; height: 1px; background: var(--line); }
  .st-rslide { position: absolute; left: 0; right: 0; top: 0; height: 52px; border-radius: var(--r-m); background: color-mix(in srgb, var(--v1) 8%, var(--glass-chip)); pointer-events: none; z-index: 0; transition: transform var(--d-2) var(--e-bounce); }
  .st-rslide.on { background: var(--panel); box-shadow: inset 0 1px 0 rgba(255, 255, 255, .72), inset 0 0 0 1.5px color-mix(in srgb, var(--v1) 42%, transparent), 0 10px 22px -8px color-mix(in srgb, var(--v1) 34%, transparent), 0 2px 6px rgba(0, 0, 0, .06); }
  .st-rslide.on::before { content: ''; position: absolute; left: 4px; top: 11px; bottom: 11px; width: 4px; border-radius: 4px; background: var(--gv); }
  .st-rslide.on.danger { box-shadow: inset 0 0 0 2px var(--bad), 0 8px 20px -8px rgba(232, 56, 79, .45); }
  .st-rslide.on.danger::before { background: var(--bad); }
  .st-row { position: absolute; left: 0; right: 0; display: flex; align-items: center; gap: var(--s-3); height: 52px; padding: 0 14px 0 16px; border: 0; border-radius: var(--r-m); background: transparent; font: inherit; font-size: var(--t-l); font-weight: 700; color: var(--ink); text-align: left; cursor: pointer; }
  .si { flex: none; display: grid; color: var(--ink-3); }
  .si :global(svg) { width: var(--i-m); height: var(--i-m); }
  .st-row.f .si { color: var(--f1); }
  :global(#stage[data-theme="dark"]) .st-row.f .si { color: var(--g1); }
  .sl { flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sv { flex: none; max-width: 230px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--t-m); font-weight: 700; color: var(--ink-2); }
  .st-row.f .sv { color: var(--ink); }
  .chev { flex: none; display: grid; color: var(--ink-3); } .chev :global(svg) { width: var(--i-s); height: var(--i-s); }

  /* Controles */
  .sw { flex: none; position: relative; width: 48px; height: 28px; border-radius: var(--r-pill); background: var(--line-2); box-shadow: inset 0 1px 3px rgba(0, 0, 0, .14); transition: background var(--d-2) var(--e-soft); }
  .sw i { position: absolute; left: 3px; top: 3px; width: 22px; height: 22px; border-radius: 50%; background: var(--tint-base); box-shadow: 0 1px 4px rgba(0, 0, 0, .28); transition: translate var(--d-2) var(--e-bounce); }
  .sw.on { background: var(--gf); } .sw.on i { translate: 20px 0; background: var(--on); }
  .cyc { flex: none; display: flex; align-items: center; gap: 2px; }
  .sarr { display: grid; place-items: center; width: 26px; height: 32px; border-radius: var(--r-s); color: var(--ink-3); }
  .sarr :global(svg) { width: 18px; height: 18px; }
  .st-row.f .sarr { color: var(--f1); }
  :global(#stage[data-theme="dark"]) .st-row.f .sarr { color: var(--g1); }
  .sarr:hover { background: var(--glass-chip); }
  .act { flex: none; height: 32px; padding: 0 14px; border-radius: var(--r-pill); display: flex; align-items: center; font-size: var(--t-m); font-weight: 800; color: var(--f1); background: var(--glass-chip); box-shadow: inset 0 0 0 1px var(--line); white-space: nowrap; }
  :global(#stage[data-theme="dark"]) .act:not(.danger) { color: var(--g1); }
  .st-row:has(.act) .sv { max-width: 176px; }
  .st-row.f .act { color: var(--on); background: var(--gf); box-shadow: none; }
  .act.danger { color: var(--bad-f); } .st-row.f .act.danger { color: var(--on); background: var(--bad); }
  :global(#stage[data-theme="dark"]) .act.danger { color: color-mix(in srgb, var(--bad) 80%, white); }
  .act.dis { opacity: .45; }
  .seg { flex: none; display: flex; gap: 3px; padding: 3px; border-radius: var(--r-pill); background: var(--line); }
  .seg span { display: flex; align-items: center; gap: 5px; height: 28px; padding: 0 12px; border-radius: var(--r-pill); font-size: var(--t-s); font-weight: 800; color: var(--ink-2); white-space: nowrap; }
  .seg span :global(svg) { width: var(--i-s); height: var(--i-s); }
  .seg span.on { background: var(--gf); color: var(--on); }

  .st-scroll { position: absolute; right: -16px; top: 0; width: 20px; touch-action: none; cursor: pointer; z-index: 2; }
  .st-scroll::before { content: ''; position: absolute; right: 8px; top: 0; bottom: 0; width: 4px; border-radius: 2px; background: var(--line); }
  .st-scroll i { position: absolute; right: 6px; width: 8px; min-height: 28px; border-radius: 4px; background: var(--gv); pointer-events: none; transition: top var(--d-2) var(--e-soft); }
  .st-fade { position: absolute; left: -18px; right: -22px; bottom: 0; height: 28px; background: linear-gradient(180deg, transparent, var(--face-hi)); pointer-events: none; transition: opacity var(--d-2); z-index: 2; }
  .st-fade.hid { opacity: 0; }
  @media (prefers-reduced-motion: reduce) { .st-mslide, .st-rslide, .st-track { transition: none; } }
</style>
