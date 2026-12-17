<script lang="ts">
  import { untrack } from 'svelte';
  import { app, LIST_COLOR, STATUS_LABEL, type MenuItem } from '../lib/store.svelte';
  import { ic, ICON, SET_ICON } from '../lib/icons';
  import { fmtDur } from '../lib/format';
  import { closeOverlay, closePrompt, MAGPIE_LABEL, MAGPIE_ORDER } from '../lib/controller.svelte';
  import {
    copying, cycleMagpie, gameSetAct, gameSetListAct, gameTabItems,
    otherPlatforms, selectTab, TAB_HELP, visibleTabs,
  } from '../lib/gameset.svelte';
  import {
    cycleGameFgEngine, fgGame, fgGameRows, fgGameRowSummary, fgHealthBadge, type FgGameRowId,
  } from '../lib/framegen.svelte';
  import {
    cycleGamePadMode, PAD_MODE_LABEL, padGame, padGameRows, padGameRowSummary, type PadGameRowId,
  } from '../lib/nexus.svelte';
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
  const fgSummary = $derived.by(() => {
    void fgGame.tick;
    void fgGame.loading;
    return fgGameRowSummary();
  });
  const isFgList = $derived(g.list === 'framegen' || g.list === 'framegen_ls' || g.list === 'framegen_opti' || g.list === 'framegen_compat');
  const fgSub = $derived(g.list === 'framegen_ls' ? 'ls' : g.list === 'framegen_opti' ? 'opti' : g.list === 'framegen_compat' ? 'compat' : undefined);
  const fgRows = $derived.by(() => {
    void fgGame.tick;
    void fgGame.busy;
    return fgGameRows(fgSub);
  });
  const fgOv = $derived(fgGame.overview);
  const fgHealth = $derived(fgHealthBadge(fgOv?.lastHealth));
  const padSummary = $derived.by(() => {
    void padGame.tick;
    void padGame.loading;
    return padGameRowSummary();
  });
  const padRows = $derived.by(() => {
    void padGame.tick;
    void padGame.loading;
    return padGameRows();
  });
  const padRoute = $derived.by(() => {
    void padGame.tick;
    const info = padGame.info;
    const det = padGame.detect;
    const mode = info?.mode ?? 'auto';
    const eff = info?.effectiveMode ?? (app.config.nexusDefaultMode ?? 'immersive');
    const conn = info?.dualSenseConnected ? (info.connectionType === 'BT' ? 'BT' : 'USB') : 'None';
    const noHh = info ? !info.hidHideInstalled : false;
    const btAudio = info?.btPolicy === 'audioHapticsBt';
    const gyroDsu = !!det?.plan.gyroDsuEnabled;
    const title = mode === 'auto'
      ? (gyroDsu
          ? `Automático · ${PAD_MODE_LABEL[eff]} + Giroscopio DSU`
          : `Automático · ${PAD_MODE_LABEL[eff]}`)
      : mode === 'native'
        ? 'Ruta directa al juego'
        : mode === 'playstation'
          ? 'DualSense virtual + Mods DSX'
          : mode === 'reading'
            ? 'Lectura y ratón (sin háptica ni gatillos)'
            : 'Emulación Xbox 360 + Motor Nexus';
    const mid = eff === 'reading'
      ? { t: 'Visor-Lectura', s: 'FakerInput · sin gatillos', warn: false }
      : eff === 'native'
        ? { t: 'HidHide pausado', s: 'Sin emulación VIIPER', warn: false }
        : noHh
          ? { t: 'Sin HidHide', s: 'Riesgo doble entrada', warn: true }
          : eff === 'playstation'
            ? { t: 'HidHide activo', s: gyroDsu ? 'DualSense + DSU' : 'DualSense virtual', warn: false }
            : { t: 'HidHide activo', s: 'Salida Xbox 360', warn: false };
    const out = eff === 'reading'
      ? { t: 'Ratón + Visor', s: 'Cursor, clics y scroll' }
      : eff === 'native'
        ? { t: 'Juego + Visor', s: (info?.bridgeEnabled ?? true) ? 'Puente HID pad.rs' : 'Solo juego' }
        : eff === 'playstation'
          ? { t: 'Juego + Visor', s: gyroDsu ? 'Puente pad.rs · DSU 26760' : 'Puente pad.rs · DSX 6969' }
          : { t: 'Juego + Visor', s: 'XInput deduplicado' };
    const caps: Array<{ t: string; tone: '' | 'ok' | 'warn' }> =
      eff === 'reading'
        ? [
            { t: 'Cursor en stick y touchpad', tone: 'ok' },
            { t: 'Scroll L1/R1 · Clics X/O', tone: 'ok' },
            { t: 'Gatillos y háptica apagados', tone: '' },
            { t: 'Combos Visor OK', tone: 'ok' },
          ]
        : eff === 'native'
          ? (conn === 'BT'
              ? [
                  { t: 'Gatillos del juego', tone: 'ok' },
                  btAudio
                    ? { t: 'Audio Haptics BT activo', tone: 'ok' }
                    : { t: 'Sin háptica HD por BT', tone: 'warn' },
                  { t: 'Combos Visor OK', tone: 'ok' },
                  { t: 'Restauración segura', tone: 'ok' },
                ]
              : [
                  { t: 'Háptica HD nativa', tone: 'ok' },
                  { t: 'Gatillos reales', tone: 'ok' },
                  { t: 'Altavoz USB', tone: 'ok' },
                  { t: 'Combos Visor OK', tone: 'ok' },
                ])
          : eff === 'playstation'
            ? [
                { t: 'Iconos PlayStation', tone: 'ok' },
                { t: gyroDsu ? 'Giroscopio DSU (26760)' : 'DSX UDP (6969)', tone: 'ok' },
                { t: 'Remapeo y touchpad', tone: 'ok' },
                { t: 'Combos Visor sin XInput', tone: 'ok' },
              ]
            : [
                { t: '100 % compatible PC', tone: 'ok' },
                { t: noHh ? 'Recomendado instalar HidHide' : 'Sin doble entrada', tone: noHh ? 'warn' : 'ok' },
                { t: 'Trigger Lab y Audio Haptics', tone: '' },
              ];
    const connBadge = conn === 'USB'
      ? { t: eff === 'native' ? 'USB · 100 % nativo' : 'USB · conectado', tone: 'ok' as const }
      : conn === 'BT'
        ? (eff === 'native' && !btAudio
            ? { t: 'Bluetooth · sin háptica HD', tone: 'warn' as const }
            : { t: 'Bluetooth · conectado', tone: 'ok' as const })
        : { t: 'Sin DualSense conectado', tone: '' as const };
    return {
      modeLabel: PAD_MODE_LABEL[mode],
      sessionActive: !!info?.sessionActive,
      padName: info?.dualSenseConnected ? (info.dualSenseModel || 'DualSense') : 'DualSense',
      connText: conn === 'USB' ? 'Cable USB' : conn === 'BT' ? 'Bluetooth' : 'En espera',
      title,
      mid,
      out,
      caps,
      connBadge,
    };
  });
  const fgBanner = $derived.by(() => {
    const ov = fgOv;
    if (!ov) return null;
    const m = ov.hw.targetMonitor;
    const hwTxt = `${m.width}×${m.height} · ${m.refreshHz} Hz${m.vrrSupported ? ' VRR' : ''}`;
    let planTxt = 'Desactivado';
    if (ov.plan.backend === 'optiScaler') {
      planTxt = `OptiScaler (${ov.plan.dllName})${ov.plan.framerateLimitFinal ? ` · Cap ${ov.plan.framerateLimitFinal} FPS` : ''}`;
    } else if (ov.plan.backend === 'losslessScaling') {
      const mode = ov.plan.fgMode.kind === 'adaptive' ? `AFG ${ov.plan.fgMode.targetFps}` : `LSFG ${ov.plan.fgMode.multiplier}×`;
      planTxt = `${mode} · Flow ${ov.plan.flowScale} %${ov.plan.fpsCapBase ? ` · Cap ${ov.plan.fpsCapBase}` : ''}`;
    }
    const ac = ov.scan?.antiCheat.length
      ? `Anti-Cheat (${ov.scan.antiCheat.map((a) => a.kind).join(', ')}): OptiScaler bloqueado`
      : null;
    return { hwTxt, planTxt, ac };
  });
  const inColls = $derived(t?.id ? platformCollections().filter((c) => c.members.includes(t.id!)).length : 0);
  const curStatus = $derived(t?.status ?? 'none');

  interface RowInfo {
    l: string;
    s?: string;
    v?: string;
    help: string;
    kind?: 'chev' | 'cycle' | 'status' | 'accent';
    danger?: boolean;
  }

  /** Etiqueta, línea secundaria, valor derecho y ayuda contextual de cada fila. */
  function info(it: MenuItem): RowInfo {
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
      case 'closegame': return g.confirm
        ? { l: closePrompt.force ? 'Pulsa A otra vez para forzar' : 'Pulsa A otra vez para cerrar', danger: true, help: 'Cierra el proceso del juego abierto actualmente.' }
        : { l: 'Cerrar juego', s: 'Termina la partida en el PC principal', help: 'Detiene la partida en curso desde el visor.' };
      case 'framegen': return {
        l: 'Frame Generation',
        s: fgSummary.detail,
        v: fgSummary.value,
        kind: 'cycle',
        help: 'Pulsa ‹ › para elegir motor al instante, o A para abrir modos, OptiScaler, FPS Cap y Avanzado. Excluyente con Magpie.',
      };
      case 'padmode': return {
        l: 'Mando (DualSense)',
        s: padSummary.detail,
        v: padSummary.value,
        kind: 'cycle',
        help: 'Pulsa ‹ › para cambiar el modo al instante (Automático, Nativo directo, Inmersivo o PlayStation / DSX), o A para ver la ruta viva y opciones Bluetooth.',
      };
      case 'magpie': return {
        l: 'Escalado con Magpie',
        s: magpie.detail,
        v: magpie.label,
        kind: 'cycle',
        help: 'Pulsa ‹ › para cambiar el modo al instante, o A para ver la descripción de cada uno.',
      };
      case 'setexe': return {
        l: 'Ejecutable…',
        s: 'Cambia el archivo que se lanza al pulsar Jugar',
        kind: 'chev',
        help: 'Elige otro ejecutable (.exe) para abrir este juego.',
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
        help: 'Usa Apollo y Moonlight para jugarlo desde el PC principal.',
      };
      case 'syncpull': return {
        l: 'Traer partida del PC principal',
        s: 'Descarga y aplica aquí la última partida guardada en el host',
        help: 'Guarda una copia local de seguridad antes de restaurar y avisa si tu partida local es más reciente.',
      };
      case 'syncpush': return {
        l: 'Subir partida al PC principal',
        s: 'Envía la partida actual de este equipo al PC principal',
        help: 'Aplica tu progreso en el host con copia previa automática; avisa si la del host es más reciente.',
      };
      case 'folder': return {
        l: 'Abrir carpeta de capturas',
        s: 'Muestra la carpeta del juego en el explorador',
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
      case 'reload': return {
        l: 'Volver a cargar las imágenes',
        s: 'Refresca portada, hero y logo desde el disco',
        help: 'Úsalo si cambiaste archivos de grafismos a mano fuera del visor.',
      };
      case 'category': return {
        l: 'Mover a otra categoría…',
        s: `Actual: ${app.platform?.name ?? ''}`,
        kind: 'chev',
        help: 'Mueve el juego y su carpeta de capturas a otra plataforma o categoría.',
      };
      case 'hide': return {
        l: 'Ocultar de la biblioteca',
        s: 'Lo oculta de las listas sin borrar sus archivos',
        help: 'Puedes volver a mostrarlo en cualquier momento desde Ajustes generales.',
      };
      case 'unhide': return {
        l: 'Volver a mostrar en la biblioteca',
        s: 'Devuelve este juego a sus listas habituales',
        help: 'Quita la marca de oculto de este título.',
      };
      case 'remove': return g.confirm
        ? { l: 'Pulsa A otra vez para quitar', s: 'Las capturas del disco no se borran', danger: true, help: 'Confirma para retirar la ficha de la biblioteca.' }
        : { l: 'Quitar de la biblioteca', s: 'Pide confirmación · las capturas no se borran', danger: true, help: 'Elimina la ficha del visor manteniendo intacta tu carpeta de capturas.' };
      default: return { l: it, help: TAB_HELP[g.tab] };
    }
  }

  const icon = (it: MenuItem) => ({
    sgdb: ICON.search,
    accent: ICON.palette,
    reload: ICON.reload,
    closegame: ICON.power,
    framegen: ICON.fg,
    padmode: ICON.pad,
    magpie: ICON.scale,
    setexe: ICON.folder,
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
  } as Record<string, string>)[it] ?? '';

  const MAGPIE_DESC: Record<string, string> = {
    off: 'Abre el juego con su tamaño normal sin usar Magpie',
    auto: 'Mide la ventana al lanzar y elige 2x o 4x',
    '2x': 'Escala siempre al doble de resolución',
    '4x': 'Escala siempre al cuádruple de resolución',
  };

  const listItems = $derived(g.list === 'magpie'
    ? MAGPIE_ORDER.map((m) => ({ l: MAGPIE_LABEL[m], s: MAGPIE_DESC[m] ?? '', on: m === magpie.mode }))
    : otherPlatforms().map((p) => ({ l: `Mover a ${p.name}`, s: 'Conserva partidas, capturas y estado', on: false })));
  const listTitle = $derived(
    g.list === 'framegen' ? 'Frame Generation'
      : g.list === 'framegen_ls' ? 'Avanzado · Lossless Scaling'
      : g.list === 'framegen_opti' ? 'Avanzado · OptiScaler'
      : g.list === 'framegen_compat' ? 'Compatibilidad y diagnóstico'
      : g.list === 'padmode' ? 'Mando (DualSense)'
      : g.list === 'magpie' ? 'Escalado con Magpie'
      : 'Mover a otra categoría',
  );

  function padRowIcon(id: PadGameRowId): string {
    if (id === 'bt_policy') return ICON.link;
    if (id === 'open_wizard') return ic(SET_ICON.shield);
    if (id === 'haptics' || id === 'haptics_gain' || id === 'test_haptics') return ICON.sliders;
    if (id === 'audio_device') return ic(SET_ICON.sound ?? SET_ICON.shield);
    return ICON.pad;
  }

  function fgRowIcon(id: FgGameRowId): string {
    if (id === 'opti_uninstall') return ICON.trash;
    if (id === 'opti_install') return ICON.import;
    if (id === 'opti_repair') return ICON.reload;
    if (id === 'switch_ls') return ICON.scale;
    if (id === 'sub_fg_ls' || id === 'sub_fg_opti' || id === 'sub_fg_compat' || id === 'adv_toggle') return ICON.sliders;
    return ICON.fg;
  }

  // Desplazamiento vertical suave dentro de las subvistas desplazables (filas de 64 px).
  const SUB_ROW_H = 64;
  const isSubScroll = $derived(isFgList || g.list === 'padmode');
  const subRowsLen = $derived(isFgList ? fgRows.length : g.list === 'padmode' ? padRows.length : 0);
  let fgViewport = $state<HTMLDivElement | null>(null);
  let fgViewH = $state(256);
  let fgOff = $state(0);
  const fgTotalH = $derived(subRowsLen * SUB_ROW_H);
  const fgMaxOff = $derived(Math.max(0, fgTotalH - fgViewH));

  $effect(() => {
    const el = fgViewport;
    if (!el || !isSubScroll) return;
    const measure = () => { fgViewH = Math.max(128, el.clientHeight); };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  });

  $effect(() => {
    if (!isSubScroll) { fgOff = 0; return; }
    const i = g.lrow;
    const top = i * SUB_ROW_H;
    const bot = top + 58 + 8;
    let cur = untrack(() => fgOff);
    if (top < cur) cur = top;
    else if (bot > cur + fgViewH) cur = bot - fgViewH;
    const next = Math.max(0, Math.min(fgMaxOff, cur));
    if (next !== untrack(() => fgOff)) fgOff = next;
  });

  function fgWheel(e: WheelEvent) {
    if (fgMaxOff <= 0) return;
    e.preventDefault();
    fgOff = Math.max(0, Math.min(fgMaxOff, Math.round(fgOff + e.deltaY * 0.6)));
  }

  const fgSummaryPills = $derived.by(() => {
    const ov = fgGame.overview;
    if (!ov) return [] as Array<{ l: string; v: string; tone?: string }>;
    const p = ov.pref;
    const pills: Array<{ l: string; v: string }> = [
      { l: 'Motor', v: ov.plan.backend === 'optiScaler' ? 'OptiScaler' : ov.plan.backend === 'losslessScaling' ? 'Lossless Scaling' : 'Apagado' },
    ];
    if (ov.plan.backend === 'losslessScaling') {
      pills.push(
        { l: 'Flow Scale', v: `${ov.plan.flowScale} %` },
        { l: 'Calidad', v: ov.plan.performanceMode ? 'Performance' : 'Balanced' },
        { l: 'Captura', v: ov.plan.captureApi.toUpperCase() },
        { l: 'Cap', v: ov.plan.fpsCapBase ? `${ov.plan.fpsCapBase} FPS` : 'Sin límite' },
      );
    } else if (ov.plan.backend === 'optiScaler') {
      pills.push(
        { l: 'DLL', v: ov.plan.dllName },
        { l: 'HUDfix', v: ov.plan.hudfix ? 'Sí' : 'No' },
        { l: 'Cap', v: ov.plan.framerateLimitFinal ? `${ov.plan.framerateLimitFinal} FPS` : 'Sin límite' },
      );
    }
    if (p.engine !== 'off' && ov.hw?.targetMonitor) {
      const m = ov.hw.targetMonitor;
      pills.push({ l: 'Pantalla', v: `${m.width}×${m.height} · ${m.refreshHz} Hz` });
    }
    return pills;
  });

  const padSummaryPills = $derived.by(() => {
    const info = padGame.info;
    if (!info) return [] as Array<{ l: string; v: string }>;
    const pills: Array<{ l: string; v: string }> = [
      { l: 'Salida', v: info.effectiveMode === 'native' ? 'DualSense nativo' : info.effectiveMode === 'playstation' ? 'DualSense virtual' : info.effectiveMode === 'reading' ? 'Ratón / Lectura' : 'Xbox 360 + Nexus' },
    ];
    if (info.effectiveMode !== 'native' && info.effectiveMode !== 'reading') {
      pills.push(
        { l: 'Háptica', v: info.effectiveHaptics ? `${info.effectiveHapticsGain} %` : 'Apagada' },
        { l: 'Gatillos', v: info.effectiveTriggers ? 'Activos' : 'Apagados' },
        { l: 'Giro DSU', v: info.effectiveGyroDsu ? 'Activo (26760)' : 'Apagado' },
      );
    }
    if (info.dualSenseConnected) {
      pills.push({ l: 'Conexión', v: info.connectionType === 'BT' ? 'Bluetooth' : 'USB' });
    }
    return pills;
  });

  const focusedFgRow = $derived(isFgList ? fgRows[g.lrow] : null);
  const focusedPadRow = $derived(g.list === 'padmode' ? padRows[g.lrow] : null);
  const focusedItem = $derived(rows[g.row]);
  const focusedInfo = $derived(focusedItem ? info(focusedItem) : null);
  const focusedDanger = $derived(
    isFgList
      ? !!focusedFgRow?.danger
      : !g.list && (focusedItem === 'remove' || (focusedItem === 'closegame' && g.confirm)),
  );
  const hintsList = $derived<Array<[string, string, string?]>>(
    isFgList
      ? (focusedFgRow?.kind === 'cycle'
          ? [['←→', 'Cambiar'], ['A', 'Siguiente', 'a'], ['B', 'Volver', 'b']]
          : [['A', 'Elegir', 'a'], ['B', 'Volver', 'b']])
      : g.list === 'padmode'
        ? (focusedPadRow?.kind === 'cycle'
            ? [['←→', 'Cambiar'], ['A', 'Siguiente', 'a'], ['B', 'Volver', 'b']]
            : focusedPadRow?.kind === 'action'
              ? [['A', 'Ejecutar', 'a'], ['B', 'Volver', 'b']]
              : [['A', 'Abrir', 'a'], ['B', 'Volver', 'b']])
        : g.list
          ? [['A', 'Elegir', 'a'], ['B', 'Volver', 'b']]
          : focusedItem === 'magpie' || focusedItem === 'framegen' || focusedItem === 'padmode'
            ? [['←→', 'Cambiar'], ['LB/RB', 'Pestaña', 'rb'], ['A', 'Opciones', 'a'], ['B', 'Cerrar', 'b']]
            : [['LB/RB', 'Pestaña', 'rb'], ['A', g.confirm ? 'Confirmar' : 'Elegir', 'a'], ['B', 'Cerrar', 'b']],
  );

  const moved = makeMoved();
  function hoverRow(e: MouseEvent, i: number) {
    if (moved(e)) { g.inRows = true; g.row = i; g.confirm = false; }
  }
  function hoverList(e: MouseEvent, i: number) {
    if (moved(e)) g.lrow = i;
  }
</script>

<div class="scrim gs-scrim" class:subopen={isSubScroll} role="presentation" onclick={(e) => { if (e.target === e.currentTarget) closeOverlay(); }}>
  <div class="glass gs-sheet" class:subopen={isSubScroll}>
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

      {#if isFgList}
        <div class="gs-subbar">
          <button type="button" class="gs-back" onclick={() => { g.list = fgSub ? 'framegen' : ''; g.lrow = 0; }}>
            {@html ICON.chevL}<span>{fgSub ? 'Frame Generation' : tabName}</span>
          </button>
          <h3 class="gs-subtit">{listTitle}</h3>
        </div>
        {#if fgBanner && !fgSub}
          <div class="gs-fg-card glass-in">
            <div class="gs-fg-top">
              <span class="gs-fg-plan">{fgBanner.planTxt}</span>
              <span class="gs-fg-hw">{fgBanner.hwTxt}</span>
            </div>
            {#if fgBanner.ac}
              <div class="gs-fg-warn">{fgBanner.ac}</div>
            {/if}
            {#if fgHealth}
              <div class="gs-fg-health" data-tone={fgHealth.tone}>
                <span class="gs-fg-dot"></span>
                <b>{fgHealth.label}</b>
                <span class="gs-fg-hdet">{fgHealth.detail}</span>
              </div>
            {/if}
          </div>
        {/if}
        <div class="gs-rows gs-fg-view" bind:this={fgViewport} onwheel={fgWheel}>
          <div class="gs-fg-track" style="transform:translateY({-fgOff}px)">
            {#if fgRows.length}
              <span class="gs-rslide" class:danger={focusedDanger} style="transform:translateY({g.lrow * SUB_ROW_H}px)" aria-hidden="true"></span>
            {/if}
            <div class="gs-rlist">
              {#each fgRows as it, i (it.id)}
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
                      <span>{it.v}</span>
                      <span class="gs-chev">{@html ICON.chevR}</span>
                    </span>
                  {/if}
                </button>
              {/each}
            </div>
          </div>
        </div>
      {:else if g.list === 'padmode'}
        <div class="gs-subbar">
          <button type="button" class="gs-back" onclick={() => { g.list = ''; }}>
            {@html ICON.chevL}<span>{tabName}</span>
          </button>
          <h3 class="gs-subtit">{listTitle}</h3>
          <span class="gs-pad-conn" data-tone={padRoute.connBadge.tone}>{padRoute.connBadge.t}</span>
        </div>
        <div class="gs-pad-card glass-in">
          <div class="gs-pad-top">
            <span class="gs-pad-title">{padRoute.title}</span>
            <span class="gs-pad-tags">
              {#if padRoute.sessionActive}
                <span class="gs-pad-live">En juego</span>
              {/if}
              <span class="gs-pad-tag">{padRoute.modeLabel}</span>
            </span>
          </div>
          <div class="gs-pad-flow">
            <div class="gs-pnode hi">
              <b>{padRoute.padName}</b>
              <small>{padRoute.connText}</small>
            </div>
            <span class="gs-parr" aria-hidden="true">→</span>
            <div class="gs-pnode" class:warn={padRoute.mid.warn}>
              <b>{padRoute.mid.t}</b>
              <small>{padRoute.mid.s}</small>
            </div>
            <span class="gs-parr" aria-hidden="true">→</span>
            <div class="gs-pnode hi">
              <b>{padRoute.out.t}</b>
              <small>{padRoute.out.s}</small>
            </div>
          </div>
          <div class="gs-pad-caps">
            {#each padRoute.caps as cap (cap.t)}
              <span class="gs-pcap" data-tone={cap.tone}>{cap.t}</span>
            {/each}
          </div>
        </div>
        <div class="gs-rows gs-fg-view" bind:this={fgViewport} onwheel={fgWheel}>
          <div class="gs-fg-track" style="transform:translateY({-fgOff}px)">
            {#if padRows.length}
              <span class="gs-rslide" style="transform:translateY({g.lrow * SUB_ROW_H}px)" aria-hidden="true"></span>
            {/if}
            <div class="gs-rlist">
              {#each padRows as it, i (it.id)}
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
                    <span class="gs-val">
                      <span class="gs-pill">{it.v}</span>
                    </span>
                  {:else}
                    <span class="gs-val">
                      <span>{it.v}</span>
                      <span class="gs-chev">{@html ICON.chevR}</span>
                    </span>
                  {/if}
                </button>
              {/each}
            </div>
          </div>
        </div>
      {:else if g.list}
        <button type="button" class="gs-back" onclick={() => { g.list = ''; }}>
          {@html ICON.chevL}<span>{tabName}</span>
        </button>
        <h3 class="gs-subtit">{listTitle}</h3>
        <div class="gs-rows">
          <span class="gs-rslide" style="transform:translateY({g.lrow * 64}px)" aria-hidden="true"></span>
          <div class="gs-rlist">
            {#each listItems as it, i}
              <button type="button" class="gs-row glass-in" class:f={g.lrow === i}
                onmousemove={(e) => hoverList(e, i)} onclick={() => { g.lrow = i; gameSetListAct(i); }}>
                <span class="gs-ico">{@html it.on ? ICON.check : (g.list === 'magpie' ? ICON.scale : ICON.move)}</span>
                <span class="gs-txt">
                  <span class="gs-lbl">{it.l}</span>
                  {#if it.s}<span class="gs-sub">{it.s}</span>{/if}
                </span>
                {#if g.list === 'category'}<span class="gs-chev">{@html ICON.chevR}</span>{/if}
              </button>
            {/each}
          </div>
        </div>
      {:else}
        {#if tabs.length > 1}
          <div class="gs-tabs" style="--n:{tabs.length};--ti:{tabIdx}">
            <span class="gs-tslide" aria-hidden="true"></span>
            <div class="gs-tlist">
              {#each tabs as tb (tb.k)}
                <button type="button" class="gs-tab" class:on={g.tab === tb.k}
                  onclick={() => selectTab(tb.k)}>
                  <span class="gs-tico">{@html tb.ico}</span>
                  <span>{tb.name}</span>
                </button>
              {/each}
            </div>
          </div>
        {/if}

        <div class="gs-rows">
          {#if rows.length}
            <span class="gs-rslide" class:danger={focusedDanger} style="transform:translateY({g.row * 64}px)" aria-hidden="true"></span>
          {/if}
          <div class="gs-rlist">
            {#each rows as it, i (it)}
              {@const d = info(it)}
              <button type="button" class="gs-row glass-in" class:f={g.row === i} class:danger={!!d.danger} data-item={it}
                onmousemove={(e) => hoverRow(e, i)} onclick={() => { g.row = i; gameSetAct(it); }}>
                <span class="gs-ico">{@html icon(it)}</span>
                <span class="gs-txt">
                  <span class="gs-lbl">{d.l}</span>
                  {#if d.s}<span class="gs-sub">{d.s}</span>{/if}
                </span>
                {#if d.kind === 'cycle'}
                  <span class="gs-val">
                    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                    <span class="gs-arr" onclick={(e) => { e.stopPropagation(); g.row = i; if (it === 'framegen') cycleGameFgEngine(t, -1); else if (it === 'padmode') void cycleGamePadMode(t, -1); else cycleMagpie(-1); }}>‹</span>
                    <span>{d.v}</span>
                    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                    <span class="gs-arr" onclick={(e) => { e.stopPropagation(); g.row = i; if (it === 'framegen') cycleGameFgEngine(t, 1); else if (it === 'padmode') void cycleGamePadMode(t, 1); else cycleMagpie(1); }}>›</span>
                  </span>
                {:else if d.kind === 'status'}
                  <span class="gs-val">
                    <span class="gs-stdot" style="background:{LIST_COLOR[curStatus].c}"></span>
                    <span>{d.v}</span>
                    <span class="gs-chev">{@html ICON.chevR}</span>
                  </span>
                {:else if d.kind === 'accent'}
                  <span class="gs-val">
                    <span class="gs-swatch"></span>
                    <span>{d.v}</span>
                    <span class="gs-chev">{@html ICON.chevR}</span>
                  </span>
                {:else if d.kind === 'chev'}
                  <span class="gs-val">
                    {#if d.v}<span>{d.v}</span>{/if}
                    <span class="gs-chev">{@html ICON.chevR}</span>
                  </span>
                {/if}
              </button>
            {/each}
          </div>
        </div>
      {/if}

      <div class="gs-ctx glass-in" class:subhide={isSubScroll}>
        <b>{isFgList ? (focusedFgRow ? `${listTitle} · ${focusedFgRow.l}` : listTitle) : g.list === 'padmode' ? (focusedPadRow ? `Mando · ${focusedPadRow.l}` : listTitle) : g.list ? listTitle : (focusedInfo ? `${tabName} · ${focusedInfo.l.replace('…', '')}` : tabName)}</b>
        <p>{isFgList ? (focusedFgRow?.help ?? 'Configura OptiScaler o Lossless Scaling para este juego.') : g.list === 'padmode' ? (focusedPadRow?.help ?? 'Elige cómo recibe el juego tu DualSense y cómo convive con Visor.') : g.list ? (g.list === 'magpie' ? 'Pulsa A para aplicar el modo o B para volver sin cambios.' : 'El juego y sus capturas pasarán a la categoría elegida.') : (focusedInfo?.help ?? TAB_HELP[g.tab])}</p>
      </div>
    </div>
  </div>
  {#if isSubScroll}
    <aside class="glass gs-inspector">
      <div class="gs-blur" aria-hidden="true"></div>
      <div class="face gs-ins-face">
        <div class="gs-ins-head">
          <span class="gs-kicker">{isFgList ? listTitle : 'Mando y háptica'}</span>
          <h3>{isFgList ? (focusedFgRow?.l ?? listTitle) : (focusedPadRow?.l ?? 'Mando')}</h3>
          {#if isFgList ? focusedFgRow?.v : focusedPadRow?.v}
            <span class="gs-ins-val">{isFgList ? focusedFgRow?.v : focusedPadRow?.v}</span>
          {/if}
        </div>
        <p class="gs-ins-help">
          {isFgList
            ? (focusedFgRow?.help ?? 'Configura OptiScaler o Lossless Scaling para este juego.')
            : (focusedPadRow?.help ?? 'Configura el modo de mando, Audio Haptics, gatillos y giroscopio para este juego.')}
        </p>
        {#if (isFgList ? fgSummaryPills : padSummaryPills).length}
          <div class="gs-ins-sec">
            <span class="gs-ins-lbl">Configuración efectiva al lanzar</span>
            <div class="gs-ins-grid">
              {#each (isFgList ? fgSummaryPills : padSummaryPills) as pill (pill.l)}
                <div class="gs-ins-stat glass-in">
                  <span>{pill.l}</span>
                  <b>{pill.v}</b>
                </div>
              {/each}
            </div>
          </div>
        {/if}
        {#if isFgList && fgGame.overview?.plan.backend === 'losslessScaling' && fgGame.overview.plan.performanceMode && fgGame.overview.hw.targetMonitor.height >= 2160}
          <div class="gs-ins-tip">
            <b>Consejo 4K / TV:</b>
            <span>En 4K con GPU de 8 GB se activa <em>Performance</em> y Flow Scale al 50 %. Si ves artefactos alrededor de textos o cámara, prueba a apagar <b>Performance Mode</b> y subir <b>Flow Scale</b> al 65–75 % en <em>Avanzado · Lossless Scaling</em>.</span>
          </div>
        {:else if !isFgList && padGame.info?.effectiveMode !== 'native' && padGame.info?.effectiveMode !== 'reading'}
          <div class="gs-ins-tip">
            <b>Audio háptico a prueba de fallos:</b>
            <span>Si cambias entre monitor y tele o desconectas auriculares en mitad de la partida, Nexus reengancha la captura de audio automáticamente al dispositivo activo.</span>
          </div>
        {/if}
      </div>
    </aside>
  {/if}
  <Hints list={hintsList} />
</div>

<style>
  /* Velo lateral: oscurece detrás de la hoja derecha dejando visible la ficha del juego a la izquierda */
  .gs-scrim {
    background: linear-gradient(90deg, color-mix(in srgb, var(--scrim) 18%, transparent) 0%, color-mix(in srgb, var(--scrim) 64%, transparent) 44%, var(--scrim) 64%);
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
  }
  .gs-sheet {
    right: var(--gut);
    top: var(--gut);
    width: 600px;
    height: calc(var(--content-end) - var(--gut));
    --r: var(--r-l);
    --bw: var(--s-3);
    cursor: default;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
    box-shadow: inset 0 1.5px 0 var(--hl), inset 0 0 0 1px var(--hl-ring), inset 0 -10px 14px -8px var(--hl-bot), inset 0 -1.5px 0 var(--line), var(--sh-3);
    animation: gsSheetIn var(--d-3) var(--e-soft);
  }
  /* Desenfoque aislado en hermano de .face: mover el deslizador no invalida la capa de backdrop-filter ni hace parpadear textos/iconos. */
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

  /* Pestañas segmentadas */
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
    height: 44px;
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

  /* Subvista */
  .gs-back {
    align-self: flex-start;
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
  }
  .gs-back :global(svg) {
    width: var(--i-s);
    height: var(--i-s);
  }
  .gs-subtit {
    margin: 0;
    font: 800 var(--t-xl)/1.2 var(--round);
    color: var(--ink);
  }

  /* Filas y riel deslizante */
  .gs-rows {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
  .gs-rlist {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
  }
  .gs-rslide {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    height: 58px;
    border-radius: var(--r-m);
    background: var(--gf);
    box-shadow: inset 0 1.5px 0 var(--hl-ring), var(--ring);
    pointer-events: none;
    z-index: 0;
    transition: transform var(--d-2) var(--e-bounce), background var(--d-1) var(--e-soft);
  }
  .gs-rslide.danger {
    background: linear-gradient(115deg, var(--bad-f), var(--bad));
    box-shadow: inset 0 1.5px 0 var(--hl-ring), 0 0 0 3px var(--bad);
  }

  .gs-row {
    position: relative;
    z-index: 1;
    appearance: none;
    border: 0;
    width: 100%;
    height: 58px;
    margin-bottom: 6px;
    padding: 0 var(--s-4);
    display: flex;
    align-items: center;
    gap: var(--s-3);
    text-align: left;
    cursor: pointer;
    color: var(--ink);
    transition: color var(--d-1) var(--e-soft);
  }
  .gs-row.f {
    background: transparent;
    box-shadow: none;
    color: var(--on);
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
    font: 700 var(--t-l)/1.2 var(--round);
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

  /* Bloque inferior contextual */
  .gs-ctx {
    margin-top: auto;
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

  /* Subvista Frame Generation: cabecera, tarjeta de estado/salud y lista desplazable */
  .gs-subbar {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    flex: none;
  }
  .gs-fg-card {
    padding: var(--s-2) var(--s-3);
    display: flex;
    flex-direction: column;
    gap: var(--s-1);
    flex: none;
  }
  .gs-fg-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-2);
    font: 700 var(--t-s)/1.25 var(--round);
  }
  .gs-fg-plan {
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .gs-fg-hw {
    color: var(--ink-2);
    flex: none;
    font-weight: 600;
  }
  .gs-fg-warn {
    padding: 4px var(--s-2);
    border-radius: var(--r-s);
    background: var(--warn);
    color: var(--ink);
    font: 700 var(--t-xs)/1.3 var(--round);
  }
  .gs-fg-health {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    font: 600 var(--t-xs)/1.3 var(--round);
    color: var(--ink-2);
    min-width: 0;
  }
  .gs-fg-health b {
    color: var(--ink);
    flex: none;
  }
  .gs-fg-hdet {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .gs-fg-dot {
    width: 8px;
    height: 8px;
    border-radius: var(--r-pill);
    flex: none;
    background: var(--ok);
  }
  .gs-fg-health[data-tone="warn"] .gs-fg-dot {
    background: var(--warn);
  }
  .gs-fg-health[data-tone="bad"] .gs-fg-dot {
    background: var(--bad);
  }
  .gs-fg-view {
    overflow: hidden;
    padding: 3px;
    margin: -3px;
  }
  .gs-fg-track {
    position: relative;
    transition: transform var(--d-2) var(--e-soft);
  }
  .gs-row.dis {
    opacity: 0.52;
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
  /* Tarjeta de ruta viva · Propuesta 1 (MDM-3) */
  .gs-pad-conn {
    margin-left: auto;
    height: 24px;
    padding: 0 var(--s-3);
    border-radius: var(--r-pill);
    display: inline-flex;
    align-items: center;
    font: 800 var(--t-xs)/1 var(--round);
    letter-spacing: 0.04em;
    text-transform: uppercase;
    background: var(--glass-chip);
    color: var(--ink-2);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .gs-pad-conn[data-tone="ok"] {
    background: color-mix(in srgb, var(--ok) 18%, var(--tint-base));
    color: var(--ok-f);
  }
  .gs-pad-conn[data-tone="warn"] {
    background: color-mix(in srgb, var(--warn) 24%, var(--tint-base));
    color: var(--ink);
  }
  .gs-pad-card {
    padding: var(--s-3) var(--s-4);
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    flex: none;
  }
  .gs-pad-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-2);
  }
  .gs-pad-title {
    font: 800 var(--t-m)/1.2 var(--round);
    color: var(--ink);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .gs-pad-tags {
    display: inline-flex;
    align-items: center;
    gap: var(--s-1);
    flex: none;
  }
  .gs-pad-live {
    padding: var(--s-1) var(--s-2);
    border-radius: var(--r-pill);
    background: color-mix(in srgb, var(--ok) 20%, var(--tint-base));
    color: var(--ok-f);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ok) 45%, transparent);
    font: 800 var(--t-xs)/1.1 var(--round);
    letter-spacing: 0.03em;
    text-transform: uppercase;
  }
  .gs-pad-tag {
    padding: var(--s-1) var(--s-3);
    border-radius: var(--r-pill);
    background: var(--gf);
    color: var(--on);
    font: 800 var(--t-xs)/1.1 var(--round);
    flex: none;
  }
  .gs-pad-flow {
    display: grid;
    grid-template-columns: 1fr auto 1fr auto 1fr;
    align-items: center;
    gap: var(--s-1);
  }
  .gs-pnode {
    padding: var(--s-2) var(--s-3);
    border-radius: var(--r-s);
    background: var(--glass-chip);
    box-shadow: inset 0 0 0 1px var(--line);
    min-width: 0;
  }
  .gs-pnode.hi {
    box-shadow: inset 0 0 0 1.5px var(--v1);
    background: color-mix(in srgb, var(--v1) 12%, var(--glass-chip));
  }
  .gs-pnode.warn {
    box-shadow: inset 0 0 0 1.5px var(--warn);
    background: color-mix(in srgb, var(--warn) 16%, var(--glass-chip));
  }
  .gs-pnode b, .gs-pnode small {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .gs-pnode b {
    font: 800 var(--t-s)/1.2 var(--round);
    color: var(--ink);
  }
  .gs-pnode small {
    font: 500 var(--t-xs)/1.2 var(--round);
    color: var(--ink-2);
  }
  .gs-parr {
    font: 800 var(--t-m)/1 var(--round);
    color: var(--v1);
  }
  .gs-pad-caps {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s-1);
  }
  .gs-pcap {
    display: inline-flex;
    align-items: center;
    height: 24px;
    padding: 0 var(--s-2);
    border-radius: var(--r-pill);
    font: 700 var(--t-xs)/1 var(--round);
    background: var(--glass-chip);
    color: var(--ink-2);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .gs-pcap[data-tone="ok"] {
    background: color-mix(in srgb, var(--ok) 15%, var(--tint-base));
    color: var(--ok-f);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ok) 35%, transparent);
  }
  .gs-pcap[data-tone="warn"] {
    background: color-mix(in srgb, var(--warn) 22%, var(--tint-base));
    color: var(--ink);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warn) 45%, transparent);
  }
  .gs-row.warn {
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warn) 55%, transparent);
  }
  /* Al entrar en un submenú configurable, la hoja pasa a la izquierda y el panel explicativo a la derecha */
  .gs-scrim.subopen {
    background: color-mix(in srgb, var(--scrim) 82%, transparent);
  }
  .gs-sheet.subopen {
    left: var(--gut);
    right: auto;
    width: 604px;
  }
  .gs-ctx.subhide {
    display: none;
  }
  .gs-inspector {
    position: absolute;
    left: calc(var(--gut) + 604px + 18px);
    right: var(--gut);
    top: var(--gut);
    height: calc(var(--content-end) - var(--gut));
    --r: var(--r-l);
    --bw: var(--s-3);
    cursor: default;
    -webkit-backdrop-filter: none;
    backdrop-filter: none;
    box-shadow: inset 0 1.5px 0 var(--hl), inset 0 0 0 1px var(--hl-ring), inset 0 -10px 14px -8px var(--hl-bot), inset 0 -1.5px 0 var(--line), var(--sh-3);
    animation: gsSheetIn var(--d-3) var(--e-soft);
  }
  .gs-ins-face {
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
    padding: var(--s-5);
    overflow-y: auto;
  }
  .gs-ins-head {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--s-1);
    padding-bottom: var(--s-3);
    border-bottom: 1px solid var(--line-2);
  }
  .gs-ins-head h3 {
    margin: 0;
    font: 800 var(--t-l)/1.2 var(--round);
    color: var(--ink);
  }
  .gs-ins-val {
    display: inline-flex;
    align-items: center;
    padding: 4px 12px;
    border-radius: var(--r-pill);
    font: 800 var(--t-xs)/1.2 var(--round);
    background: var(--gf);
    color: var(--on);
    margin-top: var(--s-1);
  }
  .gs-ins-help {
    margin: 0;
    font: 600 var(--t-m)/1.55 var(--round);
    color: var(--ink-2);
  }
  .gs-ins-sec {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
  }
  .gs-ins-lbl {
    font: 800 var(--t-xs)/1.1 var(--round);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--ink-3);
  }
  .gs-ins-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--s-2);
  }
  .gs-ins-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--s-2) var(--s-3);
    border-radius: var(--r-s);
  }
  .gs-ins-stat span {
    font: 600 var(--t-xs)/1.2 var(--round);
    color: var(--ink-3);
  }
  .gs-ins-stat b {
    font: 800 var(--t-s)/1.25 var(--round);
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .gs-ins-tip {
    margin-top: auto;
    padding: var(--s-3) var(--s-4);
    border-radius: var(--r-m);
    background: color-mix(in srgb, var(--v1) 12%, var(--glass-chip));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--v1) 30%, transparent);
    font: 600 var(--t-s)/1.45 var(--round);
    color: var(--ink-2);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .gs-ins-tip b {
    color: var(--ink);
    font-weight: 800;
  }
  @media (max-width: 1120px) {
    .gs-inspector { display: none; }
    .gs-sheet.subopen { left: auto; right: var(--gut); width: 600px; }
    .gs-ctx.subhide { display: block; }
  }
  :global(.tablet) .gs-inspector { display: none; }
  :global(.tablet) .gs-sheet.subopen { left: auto; right: var(--gut); width: 600px; }
  :global(.tablet) .gs-ctx.subhide { display: block; }
</style>
