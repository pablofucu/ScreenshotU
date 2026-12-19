<script lang="ts">
  import { app, LIST_COLOR, STATUS_LABEL, type MenuItem } from '../lib/store.svelte';
  import { ic, ICON, SET_ICON } from '../lib/icons';
  import { fmtDur } from '../lib/format';
  import { closeOverlay, closePrompt, MAGPIE_LABEL } from '../lib/controller.svelte';
  import {
    arteSubItems, copying, fgSubRows, gameSetAct, gameSetBack, gameSetListAct,
    gameTabItems, gestionSubItems, isInlineCycleRow, launchSubItems, otherPlatforms,
    padAdvRows, selectTab, TAB_HELP, visibleTabs, type GameRowId,
  } from '../lib/gameset.svelte';
  import { fgGame, fgGameRows, fgHealthBadge, type FgGameRow, type FgGameRowId } from '../lib/framegen.svelte';
  import { padGame, padGameRows, type PadGameRow, type PadGameRowId } from '../lib/nexus.svelte';
  import { platformCollections } from '../lib/coleccion.svelte';
  import { fmtRelease } from '../lib/release.svelte';
  import Hints from '../components/Hints.svelte';
  import MiniCover from '../components/MiniCover.svelte';
  import { makeMoved } from '../lib/pointer';

  const g = $derived(app.gameSet);
  const t = $derived(app.platform?.titles[g.title]);
  const tabs = $derived(visibleTabs(t).map(([k, name, ico]) => ({ k, name, ico })));
  const tabIdx = $derived(Math.max(0, tabs.findIndex((tb) => tb.k === g.tab)));
  const rows = $derived(gameTabItems(t, g.tab));
  const tabName = $derived(tabs.find((tb) => tb.k === g.tab)?.name ?? '');

  const magpie = $derived.by(() => {
    void app.magpieTick;
    const m = t?.magpieMode ?? 'off';
    return { mode: m, label: MAGPIE_LABEL[m], detail: m !== 'off' ? (t?.magpieSummary ?? 'Se configura al lanzarlo') : 'Sin escalado adicional' };
  });

  const fgBaseRows = $derived.by(() => {
    void fgGame.tick;
    void fgGame.loading;
    void fgGame.busy;
    return fgGameRows();
  });
  const fgOv = $derived(fgGame.overview);
  const fgHealth = $derived(fgHealthBadge(fgOv?.lastHealth));
  const fgActive = $derived((fgOv?.pref.engine ?? 'off') !== 'off');

  const padBaseRows = $derived.by(() => {
    void padGame.tick;
    void padGame.loading;
    return padGameRows();
  });
  const padActive = $derived(!!padGame.info?.dualSenseConnected || (padGame.info?.mode ?? 'auto') !== 'auto');

  const isFgSub = $derived(g.list === 'fg_ls' || g.list === 'fg_opti' || g.list === 'fg_compat');
  const fgSubList = $derived<FgGameRow[]>(isFgSub ? fgSubRows(g.list as 'fg_ls' | 'fg_opti' | 'fg_compat') : []);
  const padSubList = $derived<PadGameRow[]>(g.list === 'pad_adv' ? padAdvRows() : []);
  const menuSubList = $derived<MenuItem[]>(
    g.list === 'arte' ? arteSubItems()
      : g.list === 'launch' ? launchSubItems(t)
      : g.list === 'gestion' ? gestionSubItems(t)
      : [],
  );
  const catSubList = $derived(g.list === 'category' ? otherPlatforms() : []);

  const fgStrip = $derived.by(() => {
    const ov = fgOv;
    if (!ov) return null;
    const m = ov.hw.targetMonitor;
    const hw = `${m.width}×${m.height} · ${m.refreshHz} Hz${m.vrrSupported ? ' VRR' : ''}`;
    let plan = 'Sin generación de fotogramas';
    if (ov.plan.backend === 'optiScaler') {
      plan = `OptiScaler (${ov.plan.dllName})${ov.plan.framerateLimitFinal ? ` · Cap ${ov.plan.framerateLimitFinal}` : ''}`;
    } else if (ov.plan.backend === 'losslessScaling') {
      const mode = ov.plan.fgMode.kind === 'adaptive' ? `AFG ${ov.plan.fgMode.targetFps}` : `LSFG ${ov.plan.fgMode.multiplier}×`;
      plan = `${mode} · Flow ${ov.plan.flowScale} %${ov.plan.fpsCapBase ? ` · Cap ${ov.plan.fpsCapBase}` : ''}`;
    }
    const ac = ov.scan?.antiCheat.length
      ? `Anti-Cheat (${ov.scan.antiCheat.map((a) => a.kind).join(', ')}): OptiScaler bloqueado`
      : null;
    return { plan, hw, ac };
  });

  const padStrip = $derived.by(() => {
    void padGame.tick;
    const info = padGame.info;
    const eff = info?.effectiveMode ?? (app.config.nexusDefaultMode ?? 'immersive');
    const conn = info?.dualSenseConnected ? (info.connectionType === 'BT' ? 'BT' : 'USB') : 'None';
    const route = eff === 'native'
      ? 'DualSense → Ruta directa al juego'
      : eff === 'playstation'
        ? 'DualSense → HidHide → PlayStation / DSX'
        : eff === 'reading'
          ? 'DualSense → Ratón / Lectura'
          : info && !info.hidHideInstalled
            ? 'DualSense → Xbox 360 (sin HidHide)'
            : 'DualSense → HidHide → Xbox 360 + Nexus';
    const badge = conn === 'USB' ? 'USB conectado' : conn === 'BT' ? 'Bluetooth' : 'En espera';
    const tone = conn === 'None' ? '' : (info && !info.hidHideInstalled && eff !== 'native' && eff !== 'reading') ? 'warn' : 'ok';
    return { route, badge, tone };
  });

  const inColls = $derived(t?.id ? platformCollections().filter((c) => c.members.includes(t.id!)).length : 0);
  const curStatus = $derived(t?.status ?? 'none');

  interface RowInfo {
    l: string;
    s?: string;
    v?: string;
    badge?: string;
    help: string;
    kind?: 'chev' | 'cycle' | 'status' | 'accent' | 'action' | 'sub';
    danger?: boolean;
    disabled?: boolean;
  }

  function menuRowInfo(it: MenuItem): RowInfo {
    switch (it) {
      case 'status': return {
        l: 'Estado en Mi lista',
        s: 'Organiza el juego dentro de la categoría',
        v: STATUS_LABEL[curStatus],
        kind: 'status',
        help: 'Marca si lo estás jugando, lo tienes pendiente, lo has terminado o lo has abandonado.',
      };
      case 'addcoll': return {
        l: 'Colecciones…',
        s: 'Agrupa juegos relacionados sin mezclar categorías',
        v: inColls ? `En ${inColls}` : 'Ninguna',
        kind: 'chev',
        help: 'Añade o quita este juego de tus colecciones dentro de esta categoría.',
      };
      case 'release': return {
        l: 'Fecha de lanzamiento…',
        s: 'Año y mes para ordenar en la biblioteca',
        v: t?.release ? fmtRelease(t.release) : 'Sin fecha',
        kind: 'chev',
        help: 'Sirve para ordenar cronológicamente la lista y el resumen anual.',
      };
      case 'sgdb': return {
        l: 'Imágenes del juego…',
        s: 'Portada, fondo, logo e icono',
        kind: 'chev',
        help: 'Descarga arte desde SteamGridDB o elige archivos locales de este PC.',
      };
      case 'accent': return {
        l: 'Color del juego…',
        s: 'Tiñe su ficha, paneles y estadísticas',
        v: t?.accentOverride ? 'Manual' : 'Automático',
        kind: 'accent',
        help: 'El cambio de color se refleja al instante en la ficha visible a la izquierda.',
      };
      case 'reload': return {
        l: 'Recargar imágenes desde disco',
        s: 'Refresca portada, hero y logo desde el disco',
        v: 'Recargar',
        kind: 'action',
        help: 'Úsalo si cambiaste archivos de grafismos a mano fuera del visor.',
      };
      case 'closegame': return g.confirm
        ? { l: closePrompt.force ? 'Pulsa A otra vez para forzar' : 'Pulsa A otra vez para cerrar', danger: true, v: 'Confirmar', kind: 'action', help: 'Cierra el proceso del juego abierto actualmente.' }
        : { l: 'Cerrar juego en curso', s: 'Termina la partida abierta en este PC', v: 'Cerrar', kind: 'action', help: 'Detiene la partida en curso desde el visor.' };
      case 'magpie': return {
        l: 'Escalado con Magpie',
        s: fgActive ? 'Excluyente con Frame Generation' : magpie.detail,
        v: magpie.label,
        kind: 'cycle',
        help: 'Pulsa ‹ › o A para cambiar el escalado al instante (Apagado, Automático, 2x, 4x).',
      };
      case 'setexe': return {
        l: t?.launchable ? (t?.launcher === 'Steam' ? 'Cambiar a ejecutable directo (.exe)…' : 'Cambiar ejecutable (.exe)…') : 'Asignar ejecutable (.exe)…',
        s: t?.launchable ? 'Elige el .exe que se lanza directamente al pulsar Jugar' : 'Vincula un .exe a este juego de la biblioteca',
        kind: 'chev',
        help: 'Elige un ejecutable (.exe) de este juego para abrirlo directamente.',
      };
      case 'setsteam': return {
        l: t?.launcher === 'Steam' ? 'Cambiar .exe de Steam…' : 'Lanzar con Steam (elegir .exe)…',
        s: t?.launcher === 'Steam' ? 'Lanza con steam://rungameid/ · elige otro .exe si cambió' : 'Selecciona el .exe del juego; detecta su AppID de Steam solo',
        kind: 'chev',
        help: 'Elige el .exe del juego instalado en Steam: detecta su AppID automáticamente y lo lanza con steam://rungameid/ sin el aviso de parámetros.',
      };
      case 'setdir': return {
        l: 'Carpeta de trabajo…',
        s: 'Directorio base al iniciar el ejecutable',
        kind: 'chev',
        help: 'Útil si el juego espera ejecutarse desde una subcarpeta concreta.',
      };
      case 'copyhere': return copying.id
        ? { l: 'Ver progreso de descarga…', s: `${copying.name} · ${copying.total ? Math.floor((copying.done / copying.total) * 100) : 0} %`, kind: 'chev', help: 'Abre el panel de descarga para ver velocidad, tiempo restante o cancelar.' }
        : { l: 'Descargar a este equipo…', s: 'Copia el juego desde el PC principal para jugarlo en local', kind: 'chev', help: 'Trae los archivos del juego a este PC cliente (con reanudación y 4 hilos).' };
      case 'streamplay': return {
        l: 'Jugar en streaming',
        s: 'Lanza el juego en el PC principal aunque esté instalado aquí',
        v: 'Lanzar',
        kind: 'action',
        help: 'Usa Apollo y Moonlight para jugarlo desde el PC principal.',
      };
      case 'syncpull': return {
        l: 'Traer partida del PC principal',
        s: 'Descarga y aplica aquí la última partida guardada en el host',
        v: 'Traer',
        kind: 'action',
        help: 'Guarda una copia local de seguridad antes de restaurar y avisa si tu partida local es más reciente.',
      };
      case 'syncpush': return {
        l: 'Subir partida al PC principal',
        s: 'Envía la partida actual de este equipo al PC principal',
        v: 'Subir',
        kind: 'action',
        help: 'Aplica tu progreso en el host con copia previa automática; avisa si la del host es más reciente.',
      };
      case 'folder': return {
        l: 'Abrir carpeta de capturas',
        s: 'Muestra la carpeta del juego en el explorador',
        kind: 'chev',
        help: 'Abre directamente el directorio donde se guardan las capturas.',
      };
      case 'addshots': return {
        l: 'Añadir capturas…',
        s: 'Importa imágenes sueltas a la galería del juego',
        kind: 'chev',
        help: 'Copia capturas externas dentro de la carpeta del juego.',
      };
      case 'saves': return {
        l: 'Partidas guardadas…',
        s: 'Copias manuales y automáticas de Ludusavi',
        kind: 'chev',
        help: 'Consulta, restaura o crea respaldos de las partidas guardadas.',
      };
      case 'phrases': return {
        l: 'Frases y repaso…',
        s: 'Glosario guardado desde el lector japonés',
        kind: 'chev',
        help: 'Repasa las frases y palabras capturadas durante la lectura.',
      };
      case 'category': return {
        l: 'Mover a otra categoría…',
        s: `Actual: ${app.platform?.name ?? ''}`,
        kind: 'chev',
        help: 'Mueve el juego y sus capturas a otra plataforma o categoría.',
      };
      case 'hide': return {
        l: 'Ocultar de la biblioteca',
        s: 'Lo oculta de las listas sin borrar sus archivos',
        v: 'Ocultar',
        kind: 'action',
        help: 'Puedes volver a mostrarlo en cualquier momento desde Ajustes generales.',
      };
      case 'unhide': return {
        l: 'Volver a mostrar en la biblioteca',
        s: 'Devuelve este juego a sus listas habituales',
        v: 'Mostrar',
        kind: 'action',
        help: 'Quita la marca de oculto de este título.',
      };
      case 'remove': return g.confirm
        ? { l: 'Pulsa A otra vez para quitar', s: 'Las capturas del disco no se borran', v: 'Confirmar', kind: 'action', danger: true, help: 'Confirma para retirar la ficha de la biblioteca.' }
        : { l: 'Quitar de la biblioteca', s: 'Pide confirmación · las capturas no se borran', v: 'Quitar', kind: 'action', danger: true, help: 'Elimina la ficha del visor manteniendo intacta tu carpeta de capturas.' };
      default: return { l: it, help: TAB_HELP[g.tab] };
    }
  }

  function mainRowInfo(it: GameRowId): RowInfo {
    if (it === 'fg:engine' || it === 'fg:mode' || it === 'fg:fpscap') {
      const id = it.slice(3) as FgGameRowId;
      const r = fgBaseRows.find((x) => x.id === id);
      return r
        ? { l: r.l, s: r.s, v: r.v, help: r.help, kind: 'cycle', disabled: r.disabled }
        : { l: 'Frame Generation', s: 'Cargando…', v: '…', help: TAB_HELP.img, kind: 'cycle' };
    }
    if (it === 'pad:mode' || it === 'pad:haptics' || it === 'pad:triggers' || it === 'pad:gyro_dsu') {
      const id = it.slice(4) as PadGameRowId;
      const r = padBaseRows.find((x) => x.id === id);
      return r
        ? { l: r.l, s: r.s, v: r.v, help: r.help, kind: 'cycle' }
        : { l: 'Mando DualSense', s: 'Cargando…', v: '…', help: TAB_HELP.pad, kind: 'cycle' };
    }
    if (it === 'reader:mode') {
      const m = app.config.readerMode || 'auto';
      const label = m === 'overlay' ? 'Una pantalla (overlay)' : m === 'browser' ? 'Doble pantalla' : 'Automático';
      return {
        l: 'Lector japonés y Texthook',
        s: m === 'overlay' ? 'Overlay nativo y Texthook sobre el juego (ideal para tele)' : m === 'browser' ? 'Abre la lectura en el navegador de otro monitor' : 'Overlay con 1 monitor · navegador con 2 o más',
        v: label,
        kind: 'cycle',
        help: 'Pulsa ‹ › o A para elegir Una pantalla (overlay sobre el juego, también en la tele con 2 pantallas), Doble pantalla o Automático.',
      };
    }
    if (it === 'sub:arte') return {
      l: 'Arte e imágenes',
      s: 'Portada SteamGridDB, color del juego y recargar desde disco',
      badge: '3 opciones',
      kind: 'sub',
      help: 'Pulsa A para gestionar portadas, fondos, color del juego y recarga.',
    };
    if (it === 'sub:fg_ls') return {
      l: 'Lossless Scaling (LSFG 3.1)',
      s: 'Performance Mode, escala de flujo, API de captura y cola',
      badge: fgOv?.plan.backend === 'losslessScaling' ? `Flow ${fgOv.plan.flowScale} %` : 'Ajustes',
      kind: 'sub',
      help: 'Subcategoría dedicada a los ajustes finos de Lossless Scaling.',
    };
    if (it === 'sub:fg_opti') return {
      l: 'OptiScaler (DX12)',
      s: 'Instalar, reparar, DLL de inyección, HUDfix y OptiPatcher',
      badge: fgOv?.manifest ? 'Instalado' : 'Ajustes',
      kind: 'sub',
      help: 'Gestiona la instalación de OptiScaler y sus opciones técnicas.',
    };
    if (it === 'sub:fg_compat') return {
      l: 'Compatibilidad y diagnóstico',
      s: 'Juego online / Anti-Cheat, ventana sin bordes y monitor de salud',
      badge: '3 opciones',
      kind: 'sub',
      help: 'Protección Anti-Cheat y diagnóstico en pantalla de Frame Generation.',
    };
    if (it === 'sub:pad_adv') {
      const n = padAdvRows().length;
      return {
        l: 'Háptica, Bluetooth y diagnóstico',
        s: 'Intensidad %, fuente de audio, política BT, prueba 3 s y detector',
        badge: padGame.info?.effectiveHaptics ? `${padGame.info.effectiveHapticsGain} %` : `${n} opciones`,
        kind: 'sub',
        help: 'Pulsa A para afinar intensidad, fuente de audio, Bluetooth y pruebas.',
      };
    }
    if (it === 'sub:launch') {
      const n = launchSubItems(t).length;
      return {
        l: 'Lanzamiento y red',
        s: 'Ejecutable, carpeta de trabajo, streaming y sincronización',
        badge: `${n} ${n === 1 ? 'opción' : 'opciones'}`,
        kind: 'sub',
        help: 'Configura cómo se lanza el juego en local o en red.',
      };
    }
    if (it === 'sub:gestion') {
      const n = gestionSubItems(t).length;
      return {
        l: 'Gestión en la biblioteca',
        s: 'Mover a otra categoría, ocultar o quitar de la biblioteca',
        badge: `${n} acciones`,
        kind: 'sub',
        help: 'Acciones de organización y borrado separadas para evitar toques accidentales.',
      };
    }
    return menuRowInfo(it as MenuItem);
  }

  function mainSectionOf(it: GameRowId, idx: number): string | null {
    const isSub = it.startsWith('sub:');
    if (idx === 0) {
      if (g.tab === 'fic') return 'Ficha';
      if (g.tab === 'img') return 'Ajustes directos';
      if (g.tab === 'pad') return 'Ajustes directos';
      return 'Archivos del juego';
    }
    const prev = rows[idx - 1];
    if (isSub && !prev?.startsWith('sub:')) {
      return g.tab === 'img' ? 'Subcategorías avanzadas' : 'Subcategorías';
    }
    return null;
  }

  const rowIcon = (it: GameRowId): string => {
    if (it.startsWith('fg:')) return ICON.fg;
    if (it.startsWith('pad:')) return ICON.pad;
    if (it === 'reader:mode') return ICON.book;
    if (it === 'sub:arte') return ICON.palette;
    if (it === 'sub:fg_ls' || it === 'sub:fg_opti' || it === 'sub:fg_compat' || it === 'sub:pad_adv') return ICON.sliders;
    if (it === 'sub:launch') return ICON.play;
    if (it === 'sub:gestion') return ICON.trash;
    return ({
      sgdb: ICON.search,
      accent: ICON.palette,
      reload: ICON.reload,
      closegame: ICON.power,
      magpie: ICON.scale,
      setexe: ICON.folder,
      setsteam: ICON.play,
      setdir: ICON.folder,
      copyhere: ICON.import,
      streamplay: ICON.play,
      syncpull: ICON.import,
      syncpush: ICON.move,
      folder: ICON.folder,
      addshots: ICON.image,
      saves: ICON.import,
      phrases: ICON.book,
      addcoll: ICON.collections,
      status: ICON.checks,
      release: ICON.calendar,
      category: ICON.move,
      hide: ICON.eyeOff,
      unhide: ICON.eye,
      remove: ICON.trash,
    } as Record<string, string>)[it] ?? ICON.sliders;
  };

  function fgRowIcon(id: FgGameRowId): string {
    if (id === 'opti_uninstall') return ICON.trash;
    if (id === 'opti_install') return ICON.import;
    if (id === 'opti_repair') return ICON.reload;
    if (id === 'switch_ls') return ICON.scale;
    return ICON.sliders;
  }

  function padRowIcon(id: PadGameRowId): string {
    if (id === 'bt_policy') return ICON.link;
    if (id === 'open_wizard') return ic(SET_ICON.shield);
    if (id === 'audio_device') return ICON.speaker;
    if (id === 'test_haptics') return ICON.play;
    return ICON.sliders;
  }

  const subMeta = $derived.by(() => {
    switch (g.list) {
      case 'arte': return { parent: 'Ficha', title: 'Arte e imágenes' };
      case 'fg_ls': return { parent: 'Imagen', title: 'Lossless Scaling (LSFG 3.1)' };
      case 'fg_opti': return { parent: 'Imagen', title: 'OptiScaler (DX12)' };
      case 'fg_compat': return { parent: 'Imagen', title: 'Compatibilidad y diagnóstico' };
      case 'pad_adv': return { parent: 'Mando', title: 'Háptica, Bluetooth y diagnóstico' };
      case 'launch': return { parent: 'Datos', title: 'Lanzamiento y red' };
      case 'gestion': return { parent: 'Datos', title: 'Gestión en la biblioteca' };
      case 'category': return { parent: 'Gestión', title: 'Mover a otra categoría' };
      default: return { parent: tabName, title: '' };
    }
  });

  const focusedCtx = $derived.by(() => {
    if (isFgSub) {
      const r = fgSubList[g.lrow];
      return { t: r ? `${subMeta.title} · ${r.l}` : subMeta.title, p: r?.help ?? 'Ajustes avanzados de Frame Generation.' };
    }
    if (g.list === 'pad_adv') {
      const r = padSubList[g.lrow];
      return { t: r ? `Mando · ${r.l}` : subMeta.title, p: r?.help ?? 'Ajustes de háptica, Bluetooth y diagnóstico.' };
    }
    if (g.list === 'arte' || g.list === 'launch' || g.list === 'gestion') {
      const it = menuSubList[g.lrow];
      const d = it ? menuRowInfo(it) : null;
      return { t: d ? `${subMeta.title} · ${d.l.replace('…', '')}` : subMeta.title, p: d?.help ?? '' };
    }
    if (g.list === 'category') {
      const p = catSubList[g.lrow];
      return { t: p ? `Mover a ${p.name}` : subMeta.title, p: 'El juego y su carpeta de capturas pasarán a la categoría elegida conservando partidas y estado.' };
    }
    const it = rows[g.row];
    const d = it ? mainRowInfo(it) : null;
    return { t: d ? `${tabName} · ${d.l.replace('…', '')}` : tabName, p: d?.help ?? TAB_HELP[g.tab] };
  });

  const hintsList = $derived.by<Array<[string, string, string?]>>(() => {
    if (g.list) {
      const isCycle =
        (isFgSub && fgSubList[g.lrow]?.kind === 'cycle') ||
        (g.list === 'pad_adv' && padSubList[g.lrow]?.kind === 'cycle');
      return isCycle
        ? [['←→', 'Cambiar'], ['A', 'Siguiente', 'a'], ['B', 'Volver', 'b']]
        : [['A', g.confirm ? 'Confirmar' : 'Elegir', 'a'], ['B', 'Volver', 'b']];
    }
    const cur = rows[g.row];
    if (isInlineCycleRow(cur)) {
      return [['←→', 'Cambiar'], ['LB/RB', 'Categoría', 'rb'], ['A', 'Siguiente', 'a'], ['B', 'Cerrar', 'b']];
    }
    const isSub = !!cur?.startsWith('sub:');
    return [['LB/RB', 'Categoría', 'rb'], ['A', isSub ? 'Abrir subcategoría' : (g.confirm ? 'Confirmar' : 'Elegir'), 'a'], ['B', 'Cerrar', 'b']];
  });

  // Mantener siempre visible la fila enfocada dentro del contenedor con scroll real.
  let scrollEl = $state<HTMLDivElement | null>(null);
  $effect(() => {
    void g.tab;
    void g.list;
    void g.row;
    void g.lrow;
    const el = scrollEl;
    if (!el) return;
    requestAnimationFrame(() => {
      const f = el.querySelector<HTMLElement>('.gs-row.f');
      if (f) f.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    });
  });

  const moved = makeMoved();
  function hoverRow(e: MouseEvent, i: number) {
    if (moved(e)) { g.inRows = true; g.row = i; g.confirm = false; }
  }
  function hoverList(e: MouseEvent, i: number) {
    if (moved(e)) { g.lrow = i; g.confirm = false; }
  }
</script>

<div class="scrim gs-scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) closeOverlay(); }}>
  <div class="glass gs-sheet">
    <div class="gs-blur" aria-hidden="true"></div>
    <div class="face">
      <div class="gs-head">
        {#if t}
          <div class="gs-cov"><MiniCover {t} acc={app.chrome.c} /></div>
        {/if}
        <div class="gs-title-blk">
          <span class="gs-kicker">Ajustes del juego</span>
          <h2>{t?.name ?? ''}</h2>
          <p class="gs-meta">
            <span>{app.platform?.name ?? ''}</span>
            {#if t?.playSeconds}<i></i><span>{fmtDur(t.playSeconds)}</span>{/if}
          </p>
        </div>
        {#if curStatus !== 'none'}
          <span class="gs-stpill" style="--sc:{LIST_COLOR[curStatus].c}">{STATUS_LABEL[curStatus]}</span>
        {/if}
      </div>

      {#if g.list}
        <div class="gs-subbar">
          <button type="button" class="gs-back" onclick={gameSetBack}>
            {@html ICON.chevL}<span>{subMeta.parent}</span>
          </button>
          <div class="gs-crumb">
            <small>/</small>
            <h3 class="gs-subtit">{subMeta.title}</h3>
          </div>
        </div>
      {:else if tabs.length > 1}
        <div class="gs-tabs" style="--n:{tabs.length};--ti:{tabIdx}">
          <span class="gs-tslide" aria-hidden="true"></span>
          <div class="gs-tlist">
            {#each tabs as tb (tb.k)}
              <button type="button" class="gs-tab" class:on={g.tab === tb.k} onclick={() => selectTab(tb.k)}>
                <span class="gs-tico">{@html tb.ico}</span>
                <span>{tb.name}</span>
                {#if (tb.k === 'img' && (fgActive || magpie.mode !== 'off')) || (tb.k === 'pad' && padActive)}
                  <i class="gs-tdot" aria-hidden="true"></i>
                {/if}
              </button>
            {/each}
          </div>
        </div>
      {/if}

      {#if !g.list && g.tab === 'img' && fgStrip}
        <div class="gs-strip" data-tone={fgStrip.ac ? 'warn' : (fgHealth?.tone ?? (fgActive ? 'ok' : ''))}>
          <span class="gs-strip-main">
            <i class="gs-sdot"></i>
            <span class="gs-strip-txt">{fgStrip.ac ?? fgStrip.plan}</span>
          </span>
          <span class="gs-strip-meta">{fgStrip.hw}</span>
        </div>
      {:else if !g.list && g.tab === 'pad'}
        <div class="gs-strip" data-tone={padStrip.tone}>
          <span class="gs-strip-main">
            <i class="gs-sdot"></i>
            <span class="gs-strip-txt">{padStrip.route}</span>
          </span>
          <span class="gs-strip-meta">{padStrip.badge}</span>
        </div>
      {/if}

      <div class="gs-scroll" bind:this={scrollEl}>
        {#if isFgSub}
          <div class="gs-rlist">
            {#each fgSubList as it, i (it.id)}
              <button type="button" class="gs-row glass-in" class:f={g.lrow === i} class:danger={!!it.danger} class:dis={!!it.disabled}
                onmousemove={(e) => hoverList(e, i)} onclick={() => { g.lrow = i; gameSetListAct(i, 0); }}>
                <span class="gs-ico">{@html fgRowIcon(it.id)}</span>
                <span class="gs-txt">
                  <span class="gs-lbl">{it.l}</span>
                  {#if it.s}<span class="gs-sub">{it.s}</span>{/if}
                </span>
                {#if it.kind === 'cycle'}
                  <span class="gs-val">
                    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                    <span class="gs-arr" onclick={(e) => { e.stopPropagation(); g.lrow = i; gameSetListAct(i, -1); }}>‹</span>
                    <span>{it.v}</span>
                    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                    <span class="gs-arr" onclick={(e) => { e.stopPropagation(); g.lrow = i; gameSetListAct(i, 1); }}>›</span>
                  </span>
                {:else if it.kind === 'action'}
                  <span class="gs-val">
                    <span class="gs-pill" class:danger={!!it.danger}>{it.v}</span>
                  </span>
                {:else}
                  <span class="gs-val">
                    {#if it.v}<span>{it.v}</span>{/if}
                    <span class="gs-chev">{@html ICON.chevR}</span>
                  </span>
                {/if}
              </button>
            {/each}
          </div>
        {:else if g.list === 'pad_adv'}
          <div class="gs-rlist">
            {#each padSubList as it, i (it.id)}
              <button type="button" class="gs-row glass-in" class:f={g.lrow === i} class:warn={!!it.warn}
                onmousemove={(e) => hoverList(e, i)} onclick={() => { g.lrow = i; gameSetListAct(i, 0); }}>
                <span class="gs-ico">{@html padRowIcon(it.id)}</span>
                <span class="gs-txt">
                  <span class="gs-lbl">{it.l}</span>
                  {#if it.s}<span class="gs-sub">{it.s}</span>{/if}
                </span>
                {#if it.kind === 'cycle'}
                  <span class="gs-val">
                    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                    <span class="gs-arr" onclick={(e) => { e.stopPropagation(); g.lrow = i; gameSetListAct(i, -1); }}>‹</span>
                    <span>{it.v}</span>
                    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                    <span class="gs-arr" onclick={(e) => { e.stopPropagation(); g.lrow = i; gameSetListAct(i, 1); }}>›</span>
                  </span>
                {:else if it.kind === 'action'}
                  <span class="gs-val"><span class="gs-pill">{it.v}</span></span>
                {:else}
                  <span class="gs-val">
                    {#if it.v}<span>{it.v}</span>{/if}
                    <span class="gs-chev">{@html ICON.chevR}</span>
                  </span>
                {/if}
              </button>
            {/each}
          </div>
        {:else if g.list === 'arte' || g.list === 'launch' || g.list === 'gestion'}
          <div class="gs-rlist">
            {#each menuSubList as it, i (it)}
              {@const d = menuRowInfo(it)}
              <button type="button" class="gs-row glass-in" class:f={g.lrow === i} class:danger={!!d.danger}
                onmousemove={(e) => hoverList(e, i)} onclick={() => { g.lrow = i; gameSetListAct(i, 0); }}>
                <span class="gs-ico">{@html rowIcon(it)}</span>
                <span class="gs-txt">
                  <span class="gs-lbl">{d.l}</span>
                  {#if d.s}<span class="gs-sub">{d.s}</span>{/if}
                </span>
                {#if d.kind === 'accent'}
                  <span class="gs-val">
                    <span class="gs-swatch"></span>
                    <span>{d.v}</span>
                    <span class="gs-chev">{@html ICON.chevR}</span>
                  </span>
                {:else if d.kind === 'action'}
                  <span class="gs-val"><span class="gs-pill" class:danger={!!d.danger}>{d.v}</span></span>
                {:else}
                  <span class="gs-val">
                    {#if d.v}<span>{d.v}</span>{/if}
                    <span class="gs-chev">{@html ICON.chevR}</span>
                  </span>
                {/if}
              </button>
            {/each}
          </div>
        {:else if g.list === 'category'}
          <div class="gs-rlist">
            {#each catSubList as p, i (p.id)}
              <button type="button" class="gs-row glass-in" class:f={g.lrow === i}
                onmousemove={(e) => hoverList(e, i)} onclick={() => { g.lrow = i; gameSetListAct(i, 0); }}>
                <span class="gs-ico">{@html ICON.move}</span>
                <span class="gs-txt">
                  <span class="gs-lbl">Mover a {p.name}</span>
                  <span class="gs-sub">Conserva partidas, capturas y estado</span>
                </span>
                <span class="gs-val"><span class="gs-chev">{@html ICON.chevR}</span></span>
              </button>
            {/each}
          </div>
        {:else}
          <div class="gs-rlist">
            {#each rows as it, i (it)}
              {@const sec = mainSectionOf(it, i)}
              {@const d = mainRowInfo(it)}
              {#if sec}
                <div class="gs-seclbl">{sec}</div>
              {/if}
              <button type="button" class="gs-row glass-in" class:f={g.row === i} class:danger={!!d.danger} class:dis={!!d.disabled} data-item={it}
                onmousemove={(e) => hoverRow(e, i)} onclick={() => { g.row = i; gameSetAct(it, 0); }}>
                <span class="gs-ico">{@html rowIcon(it)}</span>
                <span class="gs-txt">
                  <span class="gs-lbl">{d.l}</span>
                  {#if d.s}<span class="gs-sub">{d.s}</span>{/if}
                </span>
                {#if d.kind === 'cycle'}
                  <span class="gs-val">
                    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                    <span class="gs-arr" onclick={(e) => { e.stopPropagation(); g.row = i; gameSetAct(it, -1); }}>‹</span>
                    <span>{d.v}</span>
                    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                    <span class="gs-arr" onclick={(e) => { e.stopPropagation(); g.row = i; gameSetAct(it, 1); }}>›</span>
                  </span>
                {:else if d.kind === 'status'}
                  <span class="gs-val">
                    <span class="gs-stdot" style="background:{LIST_COLOR[curStatus].c}"></span>
                    <span>{d.v}</span>
                    <span class="gs-chev">{@html ICON.chevR}</span>
                  </span>
                {:else if d.kind === 'sub'}
                  <span class="gs-val">
                    {#if d.badge}<span class="gs-subbadge">{d.badge}</span>{/if}
                    <span class="gs-chev">{@html ICON.chevR}</span>
                  </span>
                {:else if d.kind === 'action'}
                  <span class="gs-val"><span class="gs-pill" class:danger={!!d.danger}>{d.v}</span></span>
                {:else}
                  <span class="gs-val">
                    {#if d.v}<span>{d.v}</span>{/if}
                    <span class="gs-chev">{@html ICON.chevR}</span>
                  </span>
                {/if}
              </button>
            {/each}
          </div>
        {/if}
      </div>

      <div class="gs-ctx glass-in">
        <b>{focusedCtx.t}</b>
        <p>{focusedCtx.p}</p>
      </div>
    </div>
  </div>
  <Hints list={hintsList} />
</div>

<style>
  /* Velo lateral: deja visible la ficha del juego a la izquierda */
  .gs-scrim {
    background: linear-gradient(90deg, color-mix(in srgb, var(--scrim) 18%, transparent) 0%, color-mix(in srgb, var(--scrim) 64%, transparent) 44%, var(--scrim) 64%);
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }
  /* Hoja siempre anclada a la derecha (sin saltos al entrar en subcategorías) */
  .gs-sheet {
    right: var(--gut);
    top: var(--gut);
    width: 604px;
    height: calc(var(--content-end) - var(--gut));
    --r: var(--r-l);
    --bw: var(--s-3);
    cursor: default;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
    box-shadow: inset 0 1.5px 0 var(--hl), inset 0 0 0 1px var(--hl-ring), inset 0 -10px 14px -8px var(--hl-bot), inset 0 -1.5px 0 var(--line), var(--sh-3);
    animation: gsSheetIn var(--d-3) var(--e-soft);
  }
  .gs-blur {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    -webkit-backdrop-filter: var(--blur-panel);
    backdrop-filter: var(--blur-panel);
    pointer-events: none;
    z-index: 0;
  }
  :global(.tablet) .gs-blur {
    display: none;
  }
  @keyframes gsSheetIn {
    from { opacity: 0; transform: translateX(var(--s-6)); }
  }
  .gs-sheet > .face {
    background: var(--panel);
    color: var(--ink);
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
    padding: var(--s-5);
  }

  /* Cabecera del juego */
  .gs-head {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    min-width: 0;
    flex: none;
  }
  .gs-cov {
    flex: none;
  }
  .gs-cov :global(.mcov) {
    width: 42px;
    height: 60px;
    border-radius: var(--r-s);
  }
  .gs-title-blk {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .gs-kicker {
    font: 800 var(--t-xs)/1.2 var(--round);
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .gs-title-blk h2 {
    margin: 0;
    font: 800 var(--t-xl)/1.2 var(--round);
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .gs-meta {
    margin: 0;
    display: flex;
    align-items: center;
    gap: var(--s-2);
    font: 500 var(--t-s)/1.2 var(--round);
    color: var(--ink-2);
  }
  .gs-meta i {
    width: var(--s-1);
    height: var(--s-1);
    border-radius: var(--r-pill);
    background: var(--ink-3);
  }
  .gs-stpill {
    flex: none;
    display: inline-flex;
    align-items: center;
    height: 30px;
    padding: 0 var(--s-3);
    border-radius: var(--r-pill);
    font: 700 var(--t-s)/1 var(--round);
    color: var(--on);
    background: linear-gradient(180deg, color-mix(in srgb, var(--sc) 70%, var(--tint-base)), var(--sc));
    box-shadow: inset 0 1px 0 var(--hl-ring), var(--sh-1);
  }

  /* 4 categorías fijas en barra segmentada */
  .gs-tabs {
    position: relative;
    padding: var(--s-1);
    border-radius: var(--r-m);
    background: var(--glass-in);
    box-shadow: inset 0 0 0 1px var(--line);
    flex: none;
  }
  .gs-tlist {
    position: relative;
    z-index: 1;
    display: grid;
    grid-template-columns: repeat(var(--n), 1fr);
  }
  .gs-tslide {
    position: absolute;
    left: var(--s-1);
    top: var(--s-1);
    bottom: var(--s-1);
    width: calc((100% - var(--s-2)) / var(--n));
    border-radius: var(--r-s);
    background: var(--gf);
    box-shadow: inset 0 1px 0 var(--hl-ring), var(--sh-1);
    transform: translateX(calc(var(--ti) * 100%));
    transition: transform var(--d-2) var(--e-bounce);
    pointer-events: none;
    z-index: 0;
  }
  .gs-tab {
    position: relative;
    z-index: 1;
    appearance: none;
    border: 0;
    background: transparent;
    height: 42px;
    padding: 0 var(--s-1);
    border-radius: var(--r-s);
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--s-2);
    font: 700 var(--t-s)/1 var(--round);
    color: var(--ink-2);
    cursor: pointer;
    transition: color var(--d-1) var(--e-soft);
  }
  .gs-tab.on {
    color: var(--on);
  }
  .gs-tico {
    width: var(--i-s);
    height: var(--i-s);
    display: grid;
    place-items: center;
    flex: none;
  }
  .gs-tico :global(svg) {
    width: 100%;
    height: 100%;
  }
  .gs-tdot {
    width: 6px;
    height: 6px;
    border-radius: var(--r-pill);
    background: var(--ok);
    flex: none;
  }
  .gs-tab.on .gs-tdot {
    background: var(--on);
  }

  /* Cabecera unificada de subcategoría */
  .gs-subbar {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    flex: none;
  }
  .gs-back {
    appearance: none;
    border: 0;
    display: inline-flex;
    align-items: center;
    gap: var(--s-1);
    height: 34px;
    padding: 0 var(--s-3);
    border-radius: var(--r-pill);
    background: var(--glass-in);
    box-shadow: inset 0 0 0 1px var(--line);
    font: 700 var(--t-s)/1 var(--round);
    color: var(--ink);
    cursor: pointer;
    flex: none;
  }
  .gs-back :global(svg) {
    width: var(--i-s);
    height: var(--i-s);
  }
  .gs-crumb {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    min-width: 0;
  }
  .gs-crumb small {
    font: 700 var(--t-m)/1 var(--round);
    color: var(--ink-3);
  }
  .gs-subtit {
    margin: 0;
    font: 800 var(--t-l)/1.2 var(--round);
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Tira compacta de estado en Imagen / Mando (1 sola línea) */
  .gs-strip {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-2);
    padding: var(--s-2) var(--s-3);
    border-radius: var(--r-s);
    background: color-mix(in srgb, var(--v1) 10%, var(--glass-in));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--v1) 28%, transparent);
    font: 700 var(--t-s)/1.2 var(--round);
    flex: none;
  }
  .gs-strip[data-tone="warn"] {
    background: color-mix(in srgb, var(--warn) 18%, var(--glass-in));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warn) 45%, transparent);
  }
  .gs-strip-main {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    min-width: 0;
  }
  .gs-sdot {
    width: 8px;
    height: 8px;
    border-radius: var(--r-pill);
    background: var(--ink-3);
    flex: none;
  }
  .gs-strip[data-tone="ok"] .gs-sdot { background: var(--ok); }
  .gs-strip[data-tone="warn"] .gs-sdot { background: var(--warn); }
  .gs-strip[data-tone="bad"] .gs-sdot { background: var(--bad); }
  .gs-strip-txt {
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .gs-strip-meta {
    color: var(--ink-2);
    font: 700 var(--t-xs)/1 var(--round);
    flex: none;
  }

  /* Contenedor con scroll real y margen interior amplio para no cortar el aro de foco ni a izquierda ni a derecha */
  .gs-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 10px 14px 14px;
    margin: -10px -14px -6px;
    scrollbar-width: thin;
    scrollbar-color: var(--line-2) transparent;
  }
  .gs-rlist {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .gs-seclbl {
    font: 800 var(--t-xs)/1 var(--round);
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
    padding: var(--s-2) var(--s-1) 2px;
  }
  .gs-seclbl:first-child {
    padding-top: 0;
  }

  .gs-row {
    position: relative;
    appearance: none;
    border: 0;
    width: 100%;
    min-height: 56px;
    padding: var(--s-2) var(--s-4);
    display: flex;
    align-items: center;
    gap: var(--s-3);
    text-align: left;
    cursor: pointer;
    color: var(--ink);
    transition: transform var(--d-2) var(--e-bounce), background var(--d-1) var(--e-soft), box-shadow var(--d-1) var(--e-soft), color var(--d-1) var(--e-soft);
  }
  .gs-row.f {
    background: var(--gf);
    box-shadow: inset 0 1.5px 0 var(--hl-ring), var(--ring);
    color: var(--on);
    transform: scale(1.012);
    z-index: 2;
  }
  .gs-row.danger.f {
    background: linear-gradient(115deg, var(--bad-f), var(--bad));
    box-shadow: inset 0 1.5px 0 var(--hl-ring), 0 0 0 3px var(--bad);
  }
  .gs-row.dis {
    opacity: 0.5;
  }
  .gs-row.warn {
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warn) 55%, transparent);
  }
  .gs-ico {
    width: 36px;
    height: 36px;
    border-radius: var(--r-s);
    display: grid;
    place-items: center;
    flex: none;
    background: color-mix(in srgb, var(--v1) 14%, var(--tint-base));
    color: var(--f1);
    transition: background var(--d-1) var(--e-soft), color var(--d-1) var(--e-soft);
  }
  .gs-row.danger .gs-ico {
    background: color-mix(in srgb, var(--bad) 14%, var(--tint-base));
    color: var(--bad);
  }
  .gs-row.f .gs-ico {
    background: color-mix(in srgb, var(--on) 22%, transparent);
    color: var(--on);
  }
  .gs-ico :global(svg) {
    width: var(--i-m);
    height: var(--i-m);
  }

  .gs-txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .gs-lbl {
    font: 700 var(--t-m)/1.2 var(--round);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .gs-sub {
    font: 500 var(--t-s)/1.2 var(--round);
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .gs-row.f .gs-sub {
    color: var(--on);
    opacity: 0.9;
  }

  .gs-val {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    flex: none;
    font: 700 var(--t-s)/1 var(--round);
    color: var(--ink-2);
  }
  .gs-row.f .gs-val {
    color: var(--on);
  }
  .gs-arr {
    width: 24px;
    height: 24px;
    border-radius: var(--r-pill);
    display: grid;
    place-items: center;
    background: var(--line);
    font: 800 var(--t-l)/1 var(--round);
    cursor: pointer;
  }
  .gs-row.f .gs-arr {
    background: color-mix(in srgb, var(--on) 22%, transparent);
  }
  .gs-subbadge {
    display: inline-flex;
    align-items: center;
    height: 24px;
    padding: 0 var(--s-2);
    border-radius: var(--r-pill);
    background: color-mix(in srgb, var(--v1) 14%, var(--tint-base));
    color: var(--f1);
    font: 800 var(--t-xs)/1 var(--round);
  }
  .gs-row.f .gs-subbadge {
    background: color-mix(in srgb, var(--on) 22%, transparent);
    color: var(--on);
  }
  .gs-pill {
    display: inline-flex;
    align-items: center;
    height: 26px;
    padding: 0 var(--s-3);
    border-radius: var(--r-pill);
    background: color-mix(in srgb, var(--f1) 14%, var(--tint-base));
    color: var(--f1);
    font: 700 var(--t-xs)/1 var(--round);
  }
  .gs-pill.danger {
    background: color-mix(in srgb, var(--bad) 15%, var(--tint-base));
    color: var(--bad);
  }
  .gs-row.f .gs-pill {
    background: color-mix(in srgb, var(--on) 22%, transparent);
    color: var(--on);
  }
  .gs-stdot {
    width: 10px;
    height: 10px;
    border-radius: var(--r-pill);
  }
  .gs-swatch {
    width: 20px;
    height: 20px;
    border-radius: var(--r-pill);
    background: var(--gv);
    box-shadow: 0 0 0 2px var(--tint-base);
  }
  .gs-chev {
    display: grid;
    place-items: center;
    opacity: 0.65;
  }
  .gs-chev :global(svg) {
    width: var(--i-s);
    height: var(--i-s);
  }
  .gs-row.f .gs-chev {
    opacity: 1;
  }

  /* Bloque inferior contextual fijo */
  .gs-ctx {
    padding: var(--s-3) var(--s-4);
    display: flex;
    flex-direction: column;
    gap: var(--s-1);
    flex: none;
  }
  .gs-ctx b {
    font: 800 var(--t-s)/1.2 var(--round);
    color: var(--ink);
  }
  .gs-ctx p {
    margin: 0;
    font: 500 var(--t-s)/1.35 var(--round);
    color: var(--ink-2);
  }
</style>
