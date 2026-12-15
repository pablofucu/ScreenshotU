<script lang="ts" module>
  import type { Achievement, AchievementSummary } from '../../lib/types';
  /** Juego de muestra para la tarjeta de logros (el que más logros tiene); se pide una vez mientras haya resultado. */
  let achSample: Promise<{ gameId: string; summary: AchievementSummary; list: Achievement[] } | null> | null = null;
</script>

<script lang="ts">
  import { app } from '../../lib/store.svelte';
  import { backend } from '../../lib/backend';
  import { ic, SET_ICON } from '../../lib/icons';
  import { comboButtons, hotkeyKeys, iconOf, monitorPos, previewOf, type Control } from '../../lib/settingsmeta';
  import { fmtDay } from '../../lib/format';
  import AchievementCard from '../AchievementCard.svelte';
  import Thumb from '../Thumb.svelte';
  import PreviewPad from './PreviewPad.svelte';
  import { GOAL_COL, type GoalKey } from '../../lib/readgoals';
  import { gm } from '../../lib/gamemode.svelte';
  import { fgGlobal } from '../../lib/framegen.svelte';
  import { connView, deviceLine } from '../../lib/connections.svelte';
  import { lb } from '../../lib/library.svelte';
  import { nt, minLabel } from '../../lib/nintendo.svelte';
  import { up } from '../../lib/updater.svelte';
  import { sg } from '../../lib/sgdb.svelte';
  import { remoteStatus } from '../../lib/remote/status.svelte';
  import { clientMode } from '../../lib/ipc';

  let {
    id, label, value, desc, ctl, secName = '', zone = 'menu',
  }: {
    id: string; label: string; value: string; desc: string; ctl: Control; secName?: string; zone?: 'menu' | 'body';
  } = $props();

  const kind = $derived(previewOf(id));
  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.sliders);

  /* ---------- datos de muestra de la biblioteca ---------- */
  const titles = $derived.by(() => {
    const plats = app.platform ? [app.platform, ...app.lib.platforms] : app.lib.platforms;
    for (const p of plats) {
      const ts = p.titles.filter((t) => !t.hidden && (t.cover || t.shots.length));
      if (ts.length >= 3) return ts;
    }
    return app.lib.platforms.flatMap((p) => p.titles).filter((t) => t.cover || t.shots.length);
  });
  const covers = $derived(titles.slice(0, 7).map((t) => ({ name: t.name, path: (t.cover ?? t.shots[0]?.path) as string })));
  /** Capturas de muestra: las del juego con más capturas, repartidas en días. */
  const shotSample = $derived.by(() => {
    const t = [...titles].sort((a, b) => b.shots.length - a.shots.length)[0];
    if (!t) return [] as Array<{ day: string; shots: string[] }>;
    const sorted = [...t.shots].sort((a, b) => b.date - a.date);
    const days: Array<{ day: string; key: string; shots: string[] }> = [];
    for (const s of sorted) {
      const key = new Date(s.date).toDateString();
      let d = days.find((x) => x.key === key);
      if (!d) { if (days.length === 3) continue; d = { day: fmtDay(s.date), key, shots: [] }; days.push(d); }
      if (d.shots.length < 4) d.shots.push(s.path);
    }
    if (app.config.shotsOrder === 'oldest') { days.reverse(); for (const d of days) d.shots.reverse(); }
    return days;
  });
  const flatShots = $derived(shotSample.flatMap((d) => d.shots).slice(0, 8));

  /* ---------- tarjeta de logros ---------- */
  let ach = $state<{ gameId: string; summary: AchievementSummary; list: Achievement[] } | null>(null);
  let achTried = $state(false);
  $effect(() => {
    if (kind !== 'achcard') return;
    let dead = false;
    achSample ??= backend.achievementsOverview().then(async (o) => {
      const g = [...o.games].sort((a, b) => b.unlocked - a.unlocked)[0];
      if (!g) return null;
      const [summary, list] = await Promise.all([
        backend.getAchievementsSummary(g.gameId, g.appId),
        backend.getGameAchievements(g.gameId, g.appId).catch(() => [] as Achievement[]),
      ]);
      return summary ? { gameId: g.gameId, summary, list } : null;
    }).catch(() => null);
    void achSample.then((r) => {
      if (!r) achSample = null;
      if (!dead) { ach = r; achTried = true; }
    });
    return () => { dead = true; };
  });
  const achTitle = $derived.by(() => {
    if (!ach) return null;
    for (const p of app.lib.platforms) for (const t of p.titles) if ((t.gameId ?? t.dir) === ach.gameId) return t;
    return null;
  });

  /* ---------- atajos, audio, monitor ---------- */
  const comboId = $derived(id === 'audiocombo' ? app.config.audioCombo : id === 'qmpad' ? app.config.overlayCombo : app.config.captureCombo);
  const mouseId = $derived(id === 'qmmouse' ? app.config.overlayMouse : app.config.captureMouse);
  const keys = $derived(hotkeyKeys(value));
  const mon = $derived(monitorPos(value));
  const dark = $derived(app.config.theme === 'dark');
  const goalCol = $derived(id.startsWith('goal') ? GOAL_COL[id.slice(4) as GoalKey]?.c : undefined);
  const goalMin = $derived(Number(/(\d+)\s*h/.exec(value)?.[1] ?? 0) * 60 + Number(/(\d+)\s*min/.exec(value)?.[1] ?? 0));

  /* ---------- datos vivos para vistas previas nuevas ---------- */
  const soundOn = $derived(id === 'capsound' ? app.config.captureSound : app.config.sound);
  const holdSecs = $derived(String((app.config.overlayHoldMs ?? 1500) / 1000).replace('.', ','));
  const gmApp = $derived.by(() => {
    if (!id.startsWith('gmapp:')) return null;
    const key = id.slice('gmapp:'.length);
    const c = gm.candidates.find((x) => x.key === key);
    const lv = app.config.gameMode?.rules?.[key] ?? c?.action ?? 'ignore';
    const ramMb = c ? Math.round(c.memoryBytes / (1024 * 1024)) : 0;
    const ramTxt = ramMb >= 1024 ? `${(ramMb / 1024).toFixed(1).replace('.', ',')} GB` : ramMb ? `${ramMb} MB` : '';
    const lvLabel = lv === 'close' ? 'Cerrar' : lv === 'pause' ? 'Pausar' : lv === 'lower' ? 'Bajar' : 'Ignorar';
    const lvCls = lv === 'close' ? 'bad' : lv === 'pause' ? 'warn' : lv === 'lower' ? 'on' : '';
    const lvDesc = {
      ignore: 'No se toca al abrir un juego.',
      lower: 'Prioridad baja + EcoQoS.',
      pause: 'Se suspende y libera RAM.',
      close: 'Cierre amable (WM_CLOSE).',
    }[lv];
    return { name: c?.label ?? key, ramTxt, lvLabel, lvCls, lvDesc };
  });
  const fgGpu = $derived(fgGlobal.hw?.primaryGpu ?? null);
  const fgVramGb = $derived(fgGpu ? (fgGpu.dedicatedVramBytes / (1024 * 1024 * 1024)).toFixed(1).replace(/\.0$/, '').replace('.', ',') : '');
  const fgMon = $derived(fgGlobal.hw?.targetMonitor ?? null);
  const fgFlow = $derived(!fgMon ? '75 %' : fgMon.height >= 2160 ? '50 %' : fgMon.height >= 1440 ? '75 %' : '100 %');
  const fgCap = $derived(fgMon ? Math.max(24, fgMon.refreshHz - 4) : 116);
  const ntMinLim = $derived(app.config.nintendoMinMinutes ?? 60);
  const connLive = $derived(connView.list.filter((d) => !d.revoked));
  const connCur = $derived(connLive[connView.sel] ?? connLive[0]);
  const ankiStyleId = $derived(app.config.ankiStyle || 'limpio');
  const stalledDays = $derived(app.config.listStalledDays ?? 30);
  const stalledAct = $derived(
    app.config.listStalledAction === 'pending' ? 'Pasar a Pendiente' : app.config.listStalledAction === 'dropped' ? 'Pasar a Abandonado' : 'Preguntar',
  );
  const trayActive = $derived(app.config.keepInTray || app.config.startWithWindows);
  const gmTotalMb = $derived(Math.round(gm.candidates.reduce((a, c) => a + c.memoryBytes, 0) / (1024 * 1024)));

  const caption: Record<string, string> = {
    theme: 'Las dos a la vez', achcard: 'Ficha del juego', titles: 'Lista de juegos', shots: 'Capturas de un juego',
    coll: 'Pestaña de una colección', pad: 'Tu mando', keys: 'Tu teclado', mouse: 'Tu ratón', audio: 'Salidas de audio', monitor: 'Tus pantallas', goal: 'Anillo de Inicio',
    sound: 'Respuesta auditiva', fullscreen: 'Ventana del visor', oncursor: 'Arranque inteligente', sgdb: 'Portada · Hero · Logo',
    qm_hold: 'Cierre de emergencia', qm_pause: 'Menú sobre el juego', peek: 'Aviso en pantalla', rumble: 'Respuesta háptica', caponly: 'Captura segura', magpie: 'Escalado Magpie',
    gm_main: 'Recursos al jugar', gm_wall: 'Wallpaper Engine', gm_prio: 'Prioridad segura', gm_relaunch: 'Ciclo de partida', gm_win: 'Estado de Windows', gm_app: 'Acción por proceso',
    fg_gpu: 'Tu tarjeta gráfica', fg_mon: 'Telemetría real', fg_ls: 'Cadencia LSFG', fg_opti: 'Paquete verificado',
    conn_net: 'Red local', conn_dev: 'Dispositivo emparejado', conn_pair: 'Emparejamiento', conn_cursor: 'Pantalla en la tablet',
    lib_tree: 'Todo en un sitio', lib_hidden: 'Juegos ocultos', lib_saves: 'Historial de partidas', lib_backup: 'Archivo de copia', lib_input: 'Periféricos', anki: 'Tarjeta en Anki',
    stalled: 'Tarjeta al arrancar', autoplay: 'Flujo automático',
    nt_acc: 'Historial de Switch', nt_min: 'Filtro de importación', nt_album: 'Álbum Switch',
    about_upd: 'Versión del visor', about_tray: 'Bandeja de Windows',
  };
</script>

<div class="pv">
  <div class="pv-cap">
    {#if kind !== 'plain'}<i class="live"></i>Vista previa · {caption[kind] ?? 'Ajuste'}{:else}Detalles{/if}
    {#if secName}<span class="pv-tag">{secName}</span>{/if}
  </div>

  <div class="box" class:plain={kind === 'plain'}>
    {#if kind === 'sound'}
      <div class="waves" class:on={soundOn} class:off={!soundOn}>
        {#each [26, 54, 86, 62, 98, 72, 42, 68, 34] as h, i (i)}
          <i style="height:{h}px;animation-delay:{i * 90}ms"></i>
        {/each}
      </div>
      <span class="badge">{@html I('speaker')}{soundOn ? (id === 'capsound' ? 'Aviso sonoro activo' : 'Sonido táctil activo') : 'En silencio'}</span>

    {:else if kind === 'fullscreen'}
      <div class="screen-frame">
        <div class="desktop-bar" style="opacity:{app.fullscreen ? 0 : 1}"><span></span><span></span><span></span></div>
        <div class="app-win" class:full={app.fullscreen} class:win={!app.fullscreen}>
          <div class="wbar"><i></i><i></i><i></i></div>
          <div class="wbody">{app.fullscreen ? '1280×720 · Pantalla completa' : 'Modo ventana'}</div>
        </div>
      </div>

    {:else if kind === 'oncursor'}
      <div class="mons">
        <div class="mon" class:on={!app.config.openOnCursor}><b>1</b><small>{!app.config.openOnCursor ? 'Último usado' : 'Principal'}</small></div>
        <div class="mon" class:on={app.config.openOnCursor}>
          <span class="cur-pin">{@html I('cursor')}</span>
          <b>2</b><small>{app.config.openOnCursor ? 'Sigue al cursor' : 'Cursor aquí'}</small>
        </div>
      </div>

    {:else if kind === 'sgdb'}
      <div class="card-stack">
        <div class="pcard" style="padding:12px">
          <div class="sgdb-cov">
            {#if covers[0]}<Thumb path={covers[0].path} />{:else}<span>Portada</span>{/if}
          </div>
          <div class="sgdb-meta">
            <div class="sgdb-hero">Hero + Logo</div>
            <span class="sgdb-txt">{id === 'sgdbnow' && sg.status ? sg.status : app.config.sgdbAuto ? 'Descarga automática al escanear' : 'Solo selección manual'}</span>
          </div>
        </div>
      </div>

    {:else if kind === 'qm_hold'}
      <div class="scene">
        <div class="qm-pill">
          <b>Menú rápido sobre el juego</b>
          <div class="qm-sub">{app.config.overlayHoldForce ? `Mantén ${holdSecs} s para forzar cierre` : 'Cierre al mantener desactivado'}</div>
          {#if app.config.overlayHoldForce}<div class="qm-bar"><i></i></div>{/if}
        </div>
      </div>

    {:else if kind === 'qm_pause'}
      <div class="scene" class:paused={app.config.overlayPause}>
        <div class="qm-pill">
          <b>{app.config.overlayPause ? 'Juego en pausa' : 'Juego activo detrás'}</b>
          <div class="qm-sub">{app.config.overlayPause ? 'Proceso congelado al abrir el menú' : 'Ideal para juegos online'}</div>
        </div>
      </div>

    {:else if kind === 'peek'}
      <div class="scene">
        <span class="scene-lbl">Pantalla del juego</span>
        <div class="peek-toast" class:off={!app.config.capturePeek}>
          <div class="pth">{#if flatShots[0]}<Thumb path={flatShots[0]} />{/if}</div>
          <span>Captura guardada</span>
        </div>
      </div>

    {:else if kind === 'rumble'}
      <div class="padbox"><PreviewPad buttons={comboButtons(app.config.captureCombo)} rumble={app.config.captureRumble} /></div>

    {:else if kind === 'caponly'}
      <div class="scene" class:paused={!app.config.captureOnlyGames}>
        <div class="qm-pill">
          <b>{app.config.captureOnlyGames ? 'Solo con un juego delante' : 'En cualquier ventana'}</b>
          <div class="qm-sub">{app.config.captureOnlyGames ? 'Ignora el escritorio para evitar capturas por error' : 'Captura también en escritorio y apps'}</div>
        </div>
      </div>

    {:else if kind === 'magpie'}
      {@const src = app.config.captureMagpie === 'source'}
      <div class="split-box">
        <div class="split-half orig" class:hi={src}>Original</div>
        <div class="split-half up" class:hi={!src}>Escalada · {app.magpieStatus?.cunny ? 'CuNNy2' : 'Anime4K'}</div>
      </div>

    {:else if kind === 'gm_main'}
      {@const on = app.config.gameMode?.enabled ?? true}
      <div class="card-stack">
        <div class="pcard"><b>Juego actual</b><span class="chip" class:on={on}>{on ? 'Prioridad +' : 'Sin cambios'}</span></div>
        <div class="pcard"><b>Programas de fondo</b><span class="chip" class:ok={on}>{on ? (gmTotalMb ? `~${gmTotalMb} MB vigilados` : 'Controlados') : 'Sin tocar'}</span></div>
        <div class="pcard col">
          <div class="pcard-row"><span>Margen libre</span><span>{on ? '86 %' : '62 %'}</span></div>
          <div class="meter"><i style="width:{on ? 86 : 62}%"></i></div>
        </div>
      </div>

    {:else if kind === 'gm_wall'}
      {@const on = app.config.gameMode?.stopWallpaper ?? true}
      <div class="card-stack">
        <div class="pcard"><b>Wallpaper Engine</b><span class="chip" class:ok={on}>{on ? 'Detenido al jugar' : 'Sigue animado'}</span></div>
        <div class="pcard"><span>{on ? 'Libera ~600 MB RAM y ~600 MB VRAM; vuelve al salir.' : 'Sigue consumiendo GPU durante la partida.'}</span></div>
      </div>

    {:else if kind === 'gm_prio'}
      {@const on = app.config.gameMode?.boostGame ?? true}
      <div class="card-stack">
        {#each [['Baja', false, false], ['Normal', !on, false], ['Por encima (segura)', on, false], ['Alta (evitada)', false, true]] as [n, a, dim] (n)}
          <div class="pcard compact" class:dim={dim}><b>{n}</b><span class="chip" class:on={a}>{a ? 'Activa' : dim ? 'Protege audio' : '—'}</span></div>
        {/each}
      </div>

    {:else if kind === 'gm_relaunch'}
      {@const on = app.config.gameMode?.relaunchClosed ?? true}
      <div class="card-stack">
        <div class="pcard"><b>1 · Al abrir el juego</b><span class="chip">Cierre amable</span></div>
        <div class="pcard"><b>2 · Al cerrar el juego</b><span class="chip" class:on={on}>{on ? 'Reabre solos' : 'Siguen cerrados'}</span></div>
      </div>

    {:else if kind === 'gm_win'}
      <div class="card-stack">
        <div class="pcard"><b>Modo Juego de Windows</b><span class="chip" class:ok={gm.win?.gameModeEnabled === true}>{gm.win?.gameModeEnabled === true ? 'Activado' : gm.win?.gameModeEnabled === false ? 'Desactivado' : 'Comprobar'}</span></div>
        <div class="pcard"><b>No molestar</b><span class="chip" class:on={gm.win?.quietNotifications}>{gm.win ? (gm.win.quietNotifications ? 'Silenciadas' : 'Activas') : '—'}</span></div>
        <div class="pcard"><b>Procesos detectados</b><span class="chip">{gm.candidates.length}</span></div>
      </div>

    {:else if kind === 'gm_app' && gmApp}
      <div class="card-stack">
        <div class="pcard"><b>{gmApp.name}{gmApp.ramTxt ? ` · ${gmApp.ramTxt}` : ''}</b><span class="chip {gmApp.lvCls}">{gmApp.lvLabel}</span></div>
        <div class="pcard"><span>{gmApp.lvDesc}</span></div>
      </div>

    {:else if kind === 'fg_gpu'}
      <div class="card-stack">
        <div class="pcard"><b>{fgGpu ? fgGpu.name : 'Tarjeta gráfica DXGI'}</b><span class="chip on">{fgVramGb ? `${fgVramGb} GB VRAM` : 'Detectando'}</span></div>
        <div class="pcard col">
          <div class="pcard-row"><span>HAGS en Windows</span><span>{fgGlobal.hw?.hagsEnabled === true ? 'Activado' : fgGlobal.hw?.hagsEnabled === false ? 'SpoofHAGS auto' : 'Por defecto'}</span></div>
          <div class="meter"><i style="width:{fgGlobal.hw?.hagsEnabled === false ? 55 : 78}%"></i></div>
        </div>
      </div>

    {:else if kind === 'fg_mon'}
      <div class="card-stack">
        <div class="pcard"><b>{fgMon ? `${fgMon.width}×${fgMon.height} · ${fgMon.refreshHz} Hz` : 'Monitor objetivo'}</b><span class="chip ok">{fgMon ? `${fgMon.vrrSupported ? 'VRR' : 'Sin VRR'} · ${fgMon.hdrActive ? 'HDR' : 'SDR'}` : 'Leyendo'}</span></div>
        <div class="pcard"><b>Cálculo automático</b><span class="chip on">{Math.floor(fgCap / 2)} → {fgCap} FPS · Flow {fgFlow}</span></div>
      </div>

    {:else if kind === 'fg_ls'}
      <div class="fg-ls-wrap">
        <div class="fg-ls-title">Cadencia LSFG 3.1 Fixed 2× ({Math.floor(fgCap / 2)} → {fgCap} FPS)</div>
        <div class="frames-row">
          <div class="frm real">Real</div>
          <div class="frm gen">LSFG</div>
          <div class="frm real">Real</div>
          <div class="frm gen" style="animation-delay:350ms">LSFG</div>
          <div class="frm real">Real</div>
        </div>
        <div class="fg-ls-sub">{fgGlobal.preflight?.lossless?.installed ? 'Lossless Scaling detectado · copia transaccional' : 'Cap base nativo por driver · sin RTSS'}</div>
      </div>

    {:else if kind === 'fg_opti'}
      {@const opti = fgGlobal.packages?.optiscaler}
      <div class="card-stack">
        <div class="pcard"><b>OptiScaler {opti ? opti.version : 'oficial'}</b><span class="chip" class:ok={!!opti}>{opti ? 'SHA-256 OK' : 'Sin descargar'}</span></div>
        <div class="pcard"><b>Inyección limpia</b><span class="chip on">dxgi.dll · HUDfix</span></div>
      </div>

    {:else if kind === 'conn_net'}
      {@const on = clientMode ? remoteStatus.online : app.config.remoteEnabled}
      <div class="radar-wrap">
        <div class="node host">{@html I('pc')}<span>{connView.info?.name || clientMode?.hostName || 'PC principal'}</span></div>
        <div class="link-line" class:on={on}></div>
        <div class="node" style="opacity:{on ? 1 : .4}">{@html I('tablet')}<span>Tablet</span></div>
      </div>
      <span class="badge">{@html I('wifi')}{on ? 'Visible en la red local' : 'Conexiones desactivadas'}</span>

    {:else if kind === 'conn_dev'}
      <div class="card-stack">
        <div class="pcard">
          {@html I(connCur?.kind === 'pc' ? 'pc' : 'tablet')}
          <div><b>{connCur?.name || clientMode?.hostName || 'Dispositivo emparejado'}</b><small>{connCur ? deviceLine(connCur) : 'Streaming Apollo / Moonlight'}</small></div>
          <span class="chip ok">{connCur || clientMode ? 'Emparejado' : 'Listo'}</span>
        </div>
        <div class="pcard"><b>Streaming Apollo / Moonlight</b><span class="chip on">{connView.apollo?.installed ? 'Disponible' : 'Listo'}</span></div>
      </div>

    {:else if kind === 'conn_pair'}
      <div class="pair-box">
        <svg class="mini-qr" viewBox="0 0 21 21" aria-hidden="true"><rect width="21" height="21" fill="#fff"/><path fill="#111" d="M1 1h7v7H1zm1 1v5h5V2zm1 1h3v3H3zM13 1h7v7h-7zm1 1v5h5V2zm1 1h3v3h-3zM1 13h7v7H1zm1 1v5h5v-5zm1 1h3v3H3zM10 2h2v2h-2zm0 4h1v3h-1zm2 2h2v2h-2zm-3 2h3v2H9zm4 1h2v2h-2zm3 0h3v2h-3zm-6 3h2v2h-2zm3 1h2v3h-2zm3-1h2v2h-2zm2 3h2v2h-2zm-8 1h2v2h-2z"/></svg>
        <div>
          <div class="pin-lbl">Código de verificación</div>
          <div class="pin-digits"><span>4</span><span>8</span><span>2</span><span>9</span></div>
        </div>
      </div>

    {:else if kind === 'conn_cursor'}
      <div class="scene screen-border">
        <span class="scene-lbl">{app.config.streamHideCursor ? 'Streaming limpio (cursor oculto)' : 'Cursor visible (trackpad)'}</span>
        {#if !app.config.streamHideCursor}<div class="cur-float">{@html I('cursor')}</div>{/if}
      </div>

    {:else if kind === 'lib_tree'}
      <div class="tree">
        <div class="tree-root">{@html I('folder')}<span>{lb.info?.dir || 'Carpeta de la biblioteca'}</span></div>
        <div class="tree-items">
          {#each ['Capturas/', 'Partidas/', 'Grafismos/', 'Glosario/', 'visor.db', 'config.json'] as item (item)}
            <div class="tree-it"><i></i><span>{item}</span></div>
          {/each}
        </div>
      </div>

    {:else if kind === 'lib_hidden'}
      <div class="hid-row">
        <div class="hid-cov">{#if covers[0]}<Thumb path={covers[0].path} />{/if}</div>
        <div class="hid-cov mid" class:shown={app.config.showHidden}>
          {#if covers[1]}<Thumb path={covers[1].path} />{/if}
          {#if app.config.showHidden}<span class="hid-lbl">Oculto</span>{/if}
        </div>
        <div class="hid-cov">{#if covers[2]}<Thumb path={covers[2].path} />{/if}</div>
      </div>

    {:else if kind === 'lib_saves'}
      <div class="card-stack">
        <div class="pcard"><b>Al cerrar el juego</b><span class="chip" class:on={app.config.savesAuto}>{app.config.savesAuto ? 'Automática' : 'Desactivada'}</span></div>
        <div class="pcard"><b>Antes del jefe final</b><span class="chip ok">Fijada</span></div>
      </div>

    {:else if kind === 'lib_backup'}
      <div class="card-stack">
        <div class="pcard"><b>visor-copia.zip</b><span class="chip on">{app.backupMedia ? 'Con medios' : 'Solo datos'}</span></div>
        <div class="pcard"><span>visor.db · config.json{app.backupMedia ? ' · Glosario/' : ''}</span></div>
      </div>

    {:else if kind === 'lib_input'}
      <div class="card-stack">
        <div class="pcard"><b>Ratón en partida</b><span class="chip" class:on={app.config.inputMouse}>{app.config.inputMouse ? 'Activo' : 'Desactivado'}</span></div>
        <div class="pcard"><b>Teclado en partida</b><span class="chip" class:on={app.config.inputKeys}>{app.config.inputKeys ? 'Activo' : 'Desactivado'}</span></div>
      </div>

    {:else if kind === 'anki'}
      {#if ankiStyleId === 'escena'}
        <div class="anki escena"><div class="dlg">桜が咲く<b>季節</b>になった。<div class="dlg-sub">Ha llegado la estación en que florecen los cerezos.</div></div></div>
      {:else if ankiStyleId === 'cuaderno'}
        <div class="anki cuaderno"><div class="cua-l"><b>きせつ</b><br>estación del año<br><span class="cua-ex">桜が咲く季節になった</span></div><div class="cua-r"><div class="seal">物語</div><div class="vert">季節</div></div></div>
      {:else if ankiStyleId === 'contexto'}
        <div class="anki contexto"><div class="ctx-s">桜が咲く<u>季節</u>になった。</div><div class="ctx-img">Captura como pista</div><small class="ctx-f">Detrás: lectura, acepciones y audio</small></div>
      {:else}
        <div class="anki limpio"><b class="lim-w">季節</b><span class="lim-s">桜が咲く<b>季節</b>になった。</span><small class="lim-m">きせつ · estación del año</small></div>
      {/if}

    {:else if kind === 'stalled'}
      <div class="card-stack" style="opacity:{app.config.listStalled ? 1 : .45}">
        <div class="pcard"><b>Juego en «Jugando»</b><span class="chip warn">Hace {stalledDays + 5} d</span></div>
        <div class="pcard"><span>Acción: <b>{stalledAct}</b></span><span class="chip on">{stalledDays} días</span></div>
      </div>

    {:else if kind === 'autoplay'}
      <div class="radar-wrap auto-row">
        <div class="pcard compact"><b>Pendiente</b></div>
        <span class="auto-arr">{app.config.listAutoPlay ? '━━▶' : '✕'}</span>
        <div class="pcard compact" class:auto-on={app.config.listAutoPlay}><b>Jugando</b></div>
      </div>

    {:else if kind === 'nt_acc'}
      <div class="radar-wrap">
        <div class="node host">{@html I('console')}<span>Switch</span></div>
        <div class="link-line" class:on={nt.connected}></div>
        <div class="node">{@html I('pc')}<span>Visor</span></div>
      </div>
      <span class="badge">{@html I('clock')}{nt.connected ? 'Sincronización cada 30 min' : 'Cuenta sin conectar'}</span>

    {:else if kind === 'nt_min'}
      <div class="card-stack">
        {#each [['Tetris 99', 20], ['Pikmin 4', 45], ['Celeste', 95], ['Zelda TotK', 840]] as [n, m] (n)}
          {@const pass = (m as number) >= ntMinLim}
          <div class="pcard compact" class:dim={!pass}><b>{n}</b><span class="chip" class:ok={pass}>{(m as number) < 60 ? `${m} min` : `${((m as number) / 60).toFixed(1).replace('.', ',')} h`}</span></div>
        {/each}
      </div>

    {:else if kind === 'nt_album'}
      <div class="radar-wrap">
        <div class="node host">{@html I('album')}<span>Álbum</span></div>
        <div class="link-line" class:on={app.config.nintendoAlbumAuto}></div>
        <div class="node">{@html I('folder')}<span>Switch/</span></div>
      </div>
      <span class="badge">{@html I('album')}{app.config.nintendoAlbumAuto ? 'Baja capturas nuevas 1 vez al día' : 'Solo manual'}</span>

    {:else if kind === 'about_upd'}
      <div class="card-stack">
        <div class="pcard"><b>Visor de capturas</b><span class="chip on">{up.phase === 'available' && up.version ? `Nueva ${up.version}` : 'Actualizado'}</span></div>
        <div class="pcard"><b>{id === 'quit' ? 'Cierre completo' : 'Estado'}</b><span class="chip" class:ok={up.phase === 'available' || up.phase === 'none'}>{id === 'quit' ? (value || 'Cierra visor y bandeja') : up.phase === 'checking' ? 'Consultando GitHub…' : up.phase === 'available' ? 'Lista para instalar' : up.phase === 'none' ? 'Estás al día' : 'Sin comprobar'}</span></div>
      </div>

    {:else if kind === 'about_tray'}
      <div class="tray-wrap">
        <div class="tray-desc">{trayActive ? 'Activo en segundo plano junto al reloj' : 'Al cerrar se detiene por completo'}</div>
        <div class="taskbar">
          <span class="task-chev">▲</span>
          <div class="tray-ico" class:off={!trayActive}>{@html I('fg')}</div>
          <span class="task-clk">21:42</span>
        </div>
      </div>

    {:else if kind === 'theme'}
      <div class="themes">
        {#each [['light', 'Claro'], ['dark', 'Noche ahumada']] as [t, n] (t)}
          <div class="tcol" class:on={(t === 'dark') === dark}>
            <div class="mini" data-theme-sample={t}>
              <div class="m-top"><i></i><b></b></div>
              <div class="m-tiles"><span class="acc"></span><span></span><span></span><span></span></div>
              <div class="m-row"><span></span><span></span></div>
            </div>
            <span class="tn">{@html I(t === 'dark' ? 'moon' : 'sun')}{n}</span>
          </div>
        {/each}
      </div>

    {:else if kind === 'achcard'}
      {#if ach}
        <div class="achwrap"><div class="achscale">
          <AchievementCard gameId={ach.gameId} title={achTitle?.name ?? ''} coverPath={achTitle?.cover ?? achTitle?.shots[0]?.path ?? null} summary={ach.summary} list={ach.list} />
        </div></div>
      {:else}
        <div class="empty">{achTried ? 'Aún no hay logros en ningún juego' : 'Cargando un juego con logros…'}</div>
      {/if}

    {:else if kind === 'titles'}
      {#if app.config.titlesView === 'grid'}
        <div class="tgrid">{#each covers.slice(0, 6) as c, k (k)}<div class="cv" class:f={k === 0}><Thumb path={c.path} /></div>{/each}</div>
      {:else}
        <div class="tcar">{#each covers.slice(0, 5) as c, k (k)}<div class="cv c{k}"><Thumb path={c.path} /></div>{/each}</div>
      {/if}

    {:else if kind === 'shots'}
      {#if app.config.shotsView === 'days'}
        <div class="sdays">
          {#each shotSample.slice(0, 2) as d (d.day)}
            <div class="sday">{d.day}</div>
            <div class="srow">{#each d.shots as p (p)}<div class="sh"><Thumb path={p} /></div>{/each}</div>
          {/each}
        </div>
      {:else}
        <div class="sgrid">{#each flatShots as p (p)}<div class="sh"><Thumb path={p} /></div>{/each}</div>
      {/if}
      <span class="badge">{@html I('sort')}{app.config.shotsOrder === 'oldest' ? 'Más antiguas primero' : 'Más recientes primero'}</span>

    {:else if kind === 'coll'}
      <div class="coll {app.config.collectionsStyle === 'multi' ? 'multi' : 'aurora'}">
        <div class="ctab"><b>Favoritos de siempre</b><small>12 juegos</small></div>
        <div class="cbody"><i class="b1"></i><i class="b2"></i><i class="b3"></i>
          {#each covers.slice(0, 4) as c, k (k)}<div class="cv"><Thumb path={c.path} /></div>{/each}
        </div>
      </div>

    {:else if kind === 'pad'}
      <div class="padbox"><PreviewPad buttons={comboButtons(comboId)} /></div>

    {:else if kind === 'keys'}
      <div class="keys">
        {#if keys.length}
          {#each keys as k, i (i)}{#if i}<span class="plus">+</span>{/if}<span class="cap" class:wide={k.length > 3}>{k}</span>{/each}
        {:else}<span class="off">Sin atajo de teclado</span>{/if}
      </div>

    {:else if kind === 'mouse'}
      <svg class="mouse" viewBox="0 0 120 170" aria-hidden="true">
        <path class="mb" d="M60 8c-28 0-46 22-46 52v48c0 32 20 54 46 54s46-22 46-54V60C106 30 88 8 60 8z" />
        <path class="mk" d="M60 8c-28 0-46 22-46 52v6h46z" /><path class="mk" d="M60 8c28 0 46 22 46 52v6H60z" />
        <rect class="mk" class:on={mouseId === 'middle'} x="53" y="24" width="14" height="30" rx="7" />
        <rect class="mk" class:on={mouseId === 'x1'} x="8" y="92" width="10" height="22" rx="4" />
        <rect class="mk" class:on={mouseId === 'x2'} x="8" y="68" width="10" height="22" rx="4" />
      </svg>

    {:else if kind === 'audio'}
      <div class="outs">
        {#each app.audioOutputs.slice(0, 4) as o (o.id)}
          <div class="out" class:on={o.default}>{@html I(/auric|head/i.test(o.name) ? 'headphones' : 'speaker')}<span>{o.name}</span>{#if o.default}{@html I('checks')}{/if}</div>
        {:else}<div class="empty">No se encontraron salidas de audio</div>{/each}
      </div>

    {:else if kind === 'monitor'}
      <div class="mons">
        {#each Array.from({ length: mon.n }, (_, k) => k + 1) as k (k)}
          <div class="mon" class:on={k === mon.cur}><b>{k}</b>{#if k === mon.cur}<small>Aquí se abre</small>{/if}</div>
        {/each}
      </div>

    {:else if kind === 'goal'}
      <div class="goal">
        <svg viewBox="0 0 120 120" aria-hidden="true"><circle class="tr" cx="60" cy="60" r="48" /><circle class="fl" cx="60" cy="60" r="48" style="stroke-dasharray:{goalMin ? 301.6 : 0} 301.6;{goalCol ? `stroke:${goalCol}` : ''}" /></svg>
        <div class="gv"><b>{goalMin ? (goalMin >= 60 && goalMin % 60 === 0 ? `${goalMin / 60} h` : `${goalMin} min`) : 'Sin meta'}</b><small>al día</small></div>
      </div>

    {:else}
      <span class="big">{@html I(iconOf(id))}</span>
    {/if}
  </div>

  <h4>{label}</h4>
  {#if ctl.kind === 'switch'}
    <div class="state" class:on={ctl.on}><i></i>{ctl.on ? 'Activado' : 'Desactivado'}{#if ctl.extra} · {ctl.extra}{/if}</div>
  {:else if value && ctl.kind !== 'seg'}
    <div class="state val">{value}</div>
  {/if}
  <p class="desc">{desc}</p>
  <div class="pv-foot">Foco actual: <b>{zone === 'menu' ? 'Categorías (riel)' : 'Ajustes (lista)'}</b> · Usa ↑↓←→ o clic</div>
</div>

<style>
  .pv { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .pv-cap { display: flex; align-items: center; gap: var(--s-2); font-size: var(--t-s); font-weight: 800; letter-spacing: .04em; text-transform: uppercase; color: var(--ink-2); }
  .live { width: 8px; height: 8px; border-radius: 50%; background: var(--ok); box-shadow: 0 0 0 3px color-mix(in srgb, var(--ok) 25%, transparent); flex: none; }
  .pv-tag { margin-left: auto; font-size: 11px; padding: 2px 9px; border-radius: var(--r-pill); background: color-mix(in srgb, var(--v1) 16%, transparent); color: var(--f1); }
  .box { position: relative; flex: none; height: 256px; margin: var(--s-3) 0 var(--s-4); border-radius: var(--r-m); overflow: hidden; background: var(--glass-in); box-shadow: inset 0 0 0 1px var(--line); display: grid; place-items: center; padding: 14px; }
  .box.plain { height: 120px; }
  h4 { margin: 0 0 var(--s-2); font-size: var(--t-xl); font-weight: 800; color: var(--ink); }
  .state { align-self: flex-start; display: flex; align-items: center; gap: var(--s-2); height: 30px; padding: 0 var(--s-3); border-radius: var(--r-pill); background: var(--glass-chip); box-shadow: inset 0 0 0 1px var(--line); font-size: var(--t-m); font-weight: 700; color: var(--ink-2); margin-bottom: var(--s-3); max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .state i { width: 10px; height: 10px; border-radius: 50%; background: var(--ink-3); flex: none; }
  .state.on { color: var(--ink); } .state.on i { background: var(--v1); box-shadow: 0 0 0 3px color-mix(in srgb, var(--v1) 30%, transparent); }
  .state.val { color: var(--f1); font-weight: 800; }
  .desc { margin: 0; font-size: var(--t-m); font-weight: 500; line-height: 1.4; color: var(--ink-2); overflow: hidden; display: -webkit-box; -webkit-line-clamp: 6; line-clamp: 6; -webkit-box-orient: vertical; }
  .pv-foot { margin-top: auto; padding-top: 10px; border-top: 1px solid var(--line); font-size: 12px; font-weight: 700; color: var(--ink-3); }
  .pv-foot b { color: var(--f1); }
  .empty { font-size: var(--t-m); font-weight: 700; color: var(--ink-2); padding: var(--s-5); text-align: center; }
  .big { width: 64px; height: 64px; border-radius: 20px; display: grid; place-items: center; color: var(--on); background: var(--gv); box-shadow: 0 8px 20px color-mix(in srgb, var(--v1) 35%, transparent); }
  .big :global(svg) { width: 34px; height: 34px; filter: drop-shadow(0 1px 2px rgba(0, 0, 0, .3)); }
  .badge { position: absolute; left: var(--s-3); bottom: var(--s-3); display: flex; align-items: center; gap: 6px; height: 28px; padding: 0 var(--s-3); border-radius: var(--r-pill); background: var(--glass-chip); box-shadow: 0 2px 8px rgba(0, 0, 0, .12); font-size: var(--t-s); font-weight: 800; color: var(--ink); }
  .badge :global(svg), .tn :global(svg), .out :global(svg), .pcard :global(svg) { width: var(--i-s); height: var(--i-s); flex: none; }

  /* Sonido: ondas animadas */
  .waves { display: flex; align-items: center; gap: 8px; height: 110px; }
  .waves i { width: 10px; border-radius: 99px; background: var(--gv); transition: 260ms var(--e-soft); }
  .waves.on i { animation: wave 1.3s ease-in-out infinite alternate; }
  .waves.off i { height: 10px !important; opacity: .28; animation: none; }
  @keyframes wave { from { transform: scaleY(.55); } to { transform: scaleY(1.12); } }

  /* Pantalla completa / ventana */
  .screen-frame { width: 280px; height: 164px; border-radius: 12px; background: #1c2433; box-shadow: 0 10px 24px rgba(0, 0, 0, .22), inset 0 0 0 3px var(--line-2); position: relative; overflow: hidden; }
  .desktop-bar { position: absolute; inset: auto 0 0 0; height: 16px; background: rgba(255, 255, 255, .14); display: flex; justify-content: center; align-items: center; gap: 4px; transition: opacity 240ms; }
  .desktop-bar span { width: 10px; height: 6px; border-radius: 2px; background: rgba(255, 255, 255, .45); }
  .app-win { position: absolute; border-radius: 8px; background: var(--gf); transition: all 300ms var(--e-bounce); display: flex; flex-direction: column; overflow: hidden; box-shadow: 0 8px 20px rgba(0, 0, 0, .35); }
  .app-win.full { inset: 0; border-radius: 9px; }
  .app-win.win { inset: 16px 32px 26px 32px; }
  .app-win .wbar { height: 15px; background: rgba(0, 0, 0, .22); display: flex; align-items: center; justify-content: flex-end; gap: 4px; padding: 0 6px; transition: height 220ms, opacity 220ms; }
  .app-win.full .wbar { height: 0; opacity: 0; }
  .app-win .wbar i { width: 6px; height: 6px; border-radius: 50%; background: rgba(255, 255, 255, .7); }
  .app-win .wbody { flex: 1; display: grid; place-items: center; color: #fff; font-weight: 800; font-size: 13px; }

  /* Tarjetas apiladas (Modo partida, Frame Gen, copias, Nintendo, etc.) */
  .card-stack { width: 100%; max-width: 348px; display: flex; flex-direction: column; gap: 8px; }
  .pcard { display: flex; align-items: center; gap: 10px; padding: 10px 13px; border-radius: 12px; background: var(--panel); box-shadow: inset 0 0 0 1px var(--line); font-size: 12.5px; color: var(--ink-2); transition: opacity 200ms, transform 220ms var(--e-soft); }
  .pcard.compact { padding: 7px 12px; }
  .pcard.dim { opacity: .42; }
  .pcard.col { flex-direction: column; align-items: stretch; }
  .pcard.auto-on { background: var(--gf); color: var(--on); }
  .pcard.auto-on b { color: var(--on); }
  .pcard b { display: block; color: var(--ink); font-size: 13.5px; font-weight: 800; }
  .pcard small { display: block; font-size: 11px; color: var(--ink-2); }
  .pcard-row { display: flex; justify-content: space-between; font-size: 11.5px; font-weight: 800; color: var(--ink); }
  .chip { margin-left: auto; padding: 3px 9px; border-radius: var(--r-pill); font-size: 11px; font-weight: 800; background: var(--glass-in); color: var(--ink-2); white-space: nowrap; }
  .chip.on { background: var(--gf); color: var(--on); }
  .chip.ok { background: color-mix(in srgb, var(--ok) 20%, transparent); color: var(--ok); }
  .chip.warn { background: color-mix(in srgb, var(--warn) 22%, transparent); color: #c47d00; }
  .chip.bad { background: color-mix(in srgb, var(--bad) 20%, transparent); color: var(--bad); }
  .meter { width: 100%; height: 9px; border-radius: 99px; background: var(--line); overflow: hidden; margin-top: 6px; }
  .meter i { display: block; height: 100%; border-radius: 99px; background: var(--gv); transition: width 260ms var(--e-soft); }

  /* SteamGridDB */
  .sgdb-cov { width: 54px; height: 74px; flex: none; border-radius: 8px; overflow: hidden; background: linear-gradient(145deg, #d92638, #6e1021); display: grid; place-items: center; color: #fff; font-size: 10px; font-weight: 900; }
  .sgdb-cov :global(img) { width: 100%; height: 100%; object-fit: cover; display: block; }
  .sgdb-meta { flex: 1; display: flex; flex-direction: column; gap: 6px; }
  .sgdb-hero { height: 38px; border-radius: 8px; background: linear-gradient(120deg, #3b2667, #bc78ec); display: grid; place-items: center; color: #fff; font-size: 11px; font-weight: 900; }
  .sgdb-txt { font-size: 11.5px; font-weight: 700; color: var(--ink); }

  /* Escena sobre el juego (QuickMenu, miniatura, captura) */
  .scene { width: 100%; max-width: 344px; height: 190px; border-radius: 14px; position: relative; overflow: hidden; background: linear-gradient(135deg, #2b3556, #4b3169 52%, #1d5975); box-shadow: 0 10px 24px rgba(0, 0, 0, .22); display: flex; align-items: center; justify-content: center; transition: filter 260ms var(--e-soft); }
  .scene.paused { filter: saturate(.42); }
  .scene.screen-border { max-width: 296px; height: 166px; border: 5px solid #1e2430; }
  .scene-lbl { color: rgba(255, 255, 255, .78); font-weight: 800; font-size: 12.5px; text-align: center; padding: 0 14px; }
  .cur-float { position: absolute; right: 52px; bottom: 38px; color: #fff; width: 22px; height: 22px; animation: curFloat 2s ease-in-out infinite alternate; }
  .cur-float :global(svg) { width: 22px; height: 22px; filter: drop-shadow(0 2px 4px rgba(0, 0, 0, .5)); }
  @keyframes curFloat { from { transform: translate(0, 0); } to { transform: translate(-14px, -10px); } }
  .peek-toast { position: absolute; right: 12px; top: 12px; width: 112px; padding: 6px; border-radius: 10px; background: rgba(20, 24, 34, .88); border: 1px solid rgba(255, 255, 255, .22); color: #fff; font-size: 10px; font-weight: 800; transition: opacity 240ms var(--e-bounce), transform 240ms var(--e-bounce); }
  .peek-toast .pth { height: 48px; border-radius: 6px; overflow: hidden; background: linear-gradient(125deg, #f59e0b, #ec4899); margin-bottom: 4px; }
  .peek-toast .pth :global(img) { width: 100%; height: 100%; object-fit: cover; display: block; }
  .peek-toast.off { opacity: 0; transform: translateX(30px) scale(.85); }
  .qm-pill { width: 240px; padding: 12px 14px; border-radius: 14px; background: rgba(22, 26, 38, .9); border: 1px solid rgba(255, 255, 255, .22); color: #fff; }
  .qm-sub { font-size: 11px; opacity: .82; margin-top: 4px; }
  .qm-bar { height: 7px; border-radius: 99px; background: rgba(255, 255, 255, .16); overflow: hidden; margin-top: 8px; }
  .qm-bar i { display: block; height: 100%; width: 100%; background: linear-gradient(90deg, #f59e0b, #ef4444); will-change: transform; animation: qmFill 1.8s ease-in-out infinite alternate; transform-origin: left; }
  @keyframes qmFill { from { transform: scaleX(.24); } to { transform: scaleX(.92); } }

  /* Magpie */
  .split-box { width: 316px; height: 166px; border-radius: 12px; overflow: hidden; display: flex; box-shadow: 0 10px 22px rgba(0, 0, 0, .22); border: 1px solid var(--line); }
  .split-half { flex: 1; display: flex; align-items: flex-end; padding: 10px; font-size: 11px; font-weight: 800; color: #fff; transition: box-shadow 200ms; }
  .split-half.orig { background: repeating-conic-gradient(#384870 0% 25%, #2d3a5c 0% 50%) 50% / 14px 14px; }
  .split-half.up { background: linear-gradient(135deg, #2c5da8, #7848b8); }
  .split-half.hi { box-shadow: inset 0 0 0 3px #fff; }

  /* Frame Gen cadencia LSFG */
  .fg-ls-wrap { text-align: center; }
  .fg-ls-title { font-size: 12px; font-weight: 800; color: var(--ink-2); }
  .fg-ls-sub { font-size: 11.5px; font-weight: 700; color: var(--ink-3); }
  .frames-row { display: flex; align-items: center; justify-content: center; gap: 6px; margin: 12px 0; }
  .frm { width: 52px; height: 40px; border-radius: 9px; display: grid; place-items: center; font-size: 11px; font-weight: 900; }
  .frm.real { background: var(--panel); color: var(--ink); box-shadow: inset 0 0 0 2px var(--line-2); }
  .frm.gen { background: var(--gf); color: var(--on); animation: fgPulse 1.4s ease-in-out infinite alternate; }
  @keyframes fgPulse { from { transform: scale(.96); opacity: .82; } to { transform: scale(1.04); opacity: 1; } }

  /* Red y nodos (Conexiones, Nintendo, Autoplay) */
  .radar-wrap { width: 292px; height: 150px; display: flex; align-items: center; justify-content: space-between; padding: 0 12px; }
  .radar-wrap.auto-row { justify-content: center; gap: 12px; height: auto; }
  .auto-arr { font-weight: 900; color: var(--f1); }
  .node { width: 76px; height: 76px; border-radius: 18px; background: var(--panel); box-shadow: var(--sh-2), inset 0 0 0 1px var(--line); display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 4px; font-size: 11px; font-weight: 800; color: var(--ink); transition: opacity 220ms; }
  .node span { max-width: 68px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .node.host { background: var(--gf); color: var(--on); }
  .node :global(svg) { width: 24px; height: 24px; }
  .link-line { flex: 1; height: 3px; background: var(--line-2); position: relative; margin: 0 8px; border-radius: 4px; overflow: hidden; }
  .link-line.on::after { content: ""; position: absolute; inset: 0; background: var(--gv); animation: flow 1.5s linear infinite; }
  @keyframes flow { from { transform: translateX(-100%); } to { transform: translateX(100%); } }

  /* Emparejamiento */
  .pair-box { display: flex; align-items: center; gap: 16px; }
  .mini-qr { width: 106px; height: 106px; background: #fff; padding: 8px; border-radius: 12px; box-shadow: 0 6px 16px rgba(0, 0, 0, .14); }
  .pin-lbl { font-size: 11.5px; font-weight: 800; color: var(--ink-2); margin-bottom: 6px; }
  .pin-digits { display: flex; gap: 6px; }
  .pin-digits span { width: 34px; height: 46px; border-radius: 10px; background: var(--panel); box-shadow: inset 0 0 0 2px color-mix(in srgb, var(--v1) 45%, transparent); display: grid; place-items: center; font: 900 22px var(--mono); color: var(--ink); }

  /* Biblioteca: árbol y ocultos */
  .tree { width: 100%; max-width: 330px; background: var(--panel); border-radius: 14px; padding: 12px 14px; box-shadow: inset 0 0 0 1px var(--line); }
  .tree-root { font-weight: 800; font-size: 13px; color: var(--f1); display: flex; align-items: center; gap: 7px; margin-bottom: 8px; }
  .tree-root span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tree-root :global(svg) { width: 16px; height: 16px; flex: none; }
  .tree-items { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
  .tree-it { display: flex; align-items: center; gap: 6px; padding: 5px 8px; border-radius: 8px; background: var(--glass-in); font-weight: 700; color: var(--ink); font-size: 12px; }
  .tree-it i { width: 7px; height: 7px; border-radius: 50%; background: var(--v1); flex: none; }
  .hid-row { display: flex; gap: 10px; align-items: center; }
  .hid-cov { width: 84px; height: 114px; border-radius: 8px; overflow: hidden; position: relative; background: linear-gradient(145deg, #1d8a74, #183f5e); box-shadow: 0 4px 10px rgba(0, 0, 0, .18); transition: opacity 240ms, transform 240ms var(--e-bounce); }
  .hid-cov :global(img) { width: 100%; height: 100%; object-fit: cover; display: block; }
  .hid-cov.mid { opacity: .08; transform: scale(.86); background: linear-gradient(145deg, #4e5878, #1f2638); }
  .hid-cov.mid.shown { opacity: .44; transform: scale(1); }
  .hid-lbl { position: absolute; inset: auto 6px 6px; text-align: center; font-size: 10px; font-weight: 900; color: #fff; text-shadow: 0 1px 3px rgba(0, 0, 0, .7); }

  /* Anki */
  .anki { width: 312px; height: 192px; border-radius: 14px; overflow: hidden; box-shadow: 0 10px 24px rgba(0, 0, 0, .18); display: flex; flex-direction: column; }
  .anki.limpio { background: var(--panel); border: 1px solid var(--line); align-items: center; justify-content: center; padding: 16px; text-align: center; gap: 8px; }
  .lim-w { font-size: 28px; color: var(--ink); }
  .lim-s { font-size: 13px; color: var(--ink-2); }
  .lim-m { font-size: 11px; color: var(--f1); font-weight: 800; }
  .anki.escena { background: linear-gradient(155deg, #27375e, #663462); color: #fff; justify-content: flex-end; padding: 12px; }
  .anki.escena .dlg { background: rgba(16, 20, 30, .86); padding: 10px 12px; border-radius: 10px; border: 1px solid rgba(255, 255, 255, .18); font-size: 12.5px; }
  .anki.escena .dlg b { color: #ffd166; }
  .dlg-sub { font-size: 10.5px; opacity: .78; margin-top: 3px; }
  .anki.cuaderno { background: #fbf4e2; color: #2b241c; border: 1px solid #e2d4b4; flex-direction: row; padding: 16px; align-items: center; justify-content: space-between; font-family: Georgia, serif; }
  .cua-l { font-size: 12px; line-height: 1.5; }
  .cua-ex { opacity: .7; }
  .cua-r { display: flex; align-items: flex-end; gap: 12px; }
  .anki.cuaderno .vert { writing-mode: vertical-rl; font-size: 24px; font-weight: 800; letter-spacing: .12em; }
  .anki.cuaderno .seal { width: 32px; height: 32px; border-radius: 6px; border: 2px solid #c9332b; color: #c9332b; display: grid; place-items: center; font-size: 12px; font-weight: 900; }
  .anki.contexto { background: var(--panel); border: 1px solid var(--line); padding: 14px; justify-content: space-between; }
  .ctx-s { font-size: 15px; font-weight: 800; color: var(--ink); }
  .ctx-s u { text-decoration-color: var(--v1); text-underline-offset: 4px; }
  .ctx-img { height: 64px; border-radius: 10px; background: linear-gradient(135deg, #f472b6, #6366f1); display: grid; place-items: center; color: #fff; font-size: 11px; font-weight: 800; }
  .ctx-f { font-size: 11px; color: var(--ink-3); }

  /* Bandeja de Windows */
  .tray-wrap { display: flex; flex-direction: column; align-items: center; gap: 14px; }
  .tray-desc { font-size: 12px; font-weight: 700; color: var(--ink-2); }
  .taskbar { width: 332px; height: 46px; border-radius: 12px; background: rgba(22, 26, 36, .92); border: 1px solid rgba(255, 255, 255, .14); padding: 0 14px; display: flex; align-items: center; justify-content: flex-end; gap: 10px; color: #eef2f8; }
  .task-chev { font-size: 11px; opacity: .6; }
  .task-clk { font-size: 12px; font-weight: 700; }
  .tray-ico { width: 28px; height: 28px; border-radius: 8px; background: var(--gf); display: grid; place-items: center; color: #fff; box-shadow: 0 0 12px color-mix(in srgb, var(--v1) 60%, transparent); transition: opacity 220ms, filter 220ms; }
  .tray-ico :global(svg) { width: 16px; height: 16px; }
  .tray-ico.off { opacity: .2; filter: grayscale(1); box-shadow: none; }

  /* Tema: una muestra de cada tema, con sus propios tokens */
  .themes { display: flex; gap: var(--s-4); }
  .tcol { display: flex; flex-direction: column; align-items: center; gap: var(--s-2); opacity: .6; transition: opacity var(--d-2), scale var(--d-2) var(--e-bounce); }
  .tcol.on { opacity: 1; scale: 1.06; }
  .mini { width: 176px; height: 108px; border-radius: var(--r-s); background: var(--face); padding: 10px; display: flex; flex-direction: column; gap: 8px; box-shadow: 0 6px 16px rgba(0, 0, 0, .14); }
  .tcol.on .mini { box-shadow: 0 0 0 3px var(--f1), 0 8px 20px color-mix(in srgb, var(--v1) 35%, transparent); }
  .m-top { display: flex; gap: 6px; align-items: center; } .m-top i { width: 14px; height: 14px; border-radius: 4px; background: var(--line-2); } .m-top b { width: 60px; height: 8px; border-radius: 4px; background: var(--panel); }
  .m-tiles { display: flex; gap: 6px; } .m-tiles span { flex: 1; height: 34px; border-radius: 6px; background: var(--panel); box-shadow: inset 0 0 0 1px var(--line); } .m-tiles .acc { background: var(--gf); }
  .m-row { display: flex; gap: 6px; } .m-row span { flex: 1; height: 22px; border-radius: 6px; background: var(--panel); }
  .tn { display: flex; align-items: center; gap: 6px; font-size: var(--t-s); font-weight: 800; color: var(--ink); }

  /* Tarjeta de logros real, escalada; sin clics (abriría la lista de logros) */
  .achwrap { width: 200px; height: 280px; scale: .86; pointer-events: none; }
  .achscale { position: relative; width: 200px; height: 280px; }
  .achscale :global(.dcover) { left: 0; top: 0; }

  /* Títulos y capturas con miniaturas reales */
  .cv, .sh { position: relative; overflow: hidden; border-radius: var(--r-xs); background: var(--line); }
  .cv :global(img), .sh :global(img) { width: 100%; height: 100%; object-fit: cover; display: block; }
  .tgrid { display: grid; grid-template-columns: repeat(3, 84px); gap: var(--s-2); }
  .tgrid .cv { height: 112px; }
  .tgrid .cv.f { box-shadow: 0 0 0 3px var(--f1); }
  .tcar { position: relative; width: 100%; height: 100%; }
  .tcar .cv { position: absolute; top: 50%; left: 50%; width: 96px; height: 136px; translate: -50% -50%; box-shadow: 0 6px 16px rgba(0, 0, 0, .2); }
  .tcar .c0 { scale: 1.2; z-index: 3; box-shadow: 0 0 0 3px var(--f1), 0 10px 24px rgba(0, 0, 0, .25); }
  .tcar .c1 { translate: calc(-50% - 112px) -50%; z-index: 2; } .tcar .c2 { translate: calc(-50% + 112px) -50%; z-index: 2; }
  .tcar .c3 { translate: calc(-50% - 204px) -50%; scale: .85; opacity: .7; } .tcar .c4 { translate: calc(-50% + 204px) -50%; scale: .85; opacity: .7; }
  .sgrid { display: grid; grid-template-columns: repeat(4, 92px); gap: 6px; margin-bottom: 28px; }
  .sgrid .sh, .srow .sh { height: 52px; }
  .sdays { display: flex; flex-direction: column; gap: 4px; width: 386px; margin-bottom: 28px; }
  .sday { font-size: var(--t-s); font-weight: 800; color: var(--ink-2); }
  .srow { display: grid; grid-template-columns: repeat(4, 92px); gap: 6px; }

  /* Colecciones */
  .coll { width: 380px; border-radius: var(--r-s); overflow: hidden; box-shadow: 0 6px 16px rgba(0, 0, 0, .14); }
  .ctab { display: flex; align-items: baseline; gap: var(--s-2); padding: 10px 14px; color: var(--on); background: var(--gf); }
  .ctab b { font-size: var(--t-l); font-weight: 800; } .ctab small { font-size: var(--t-s); font-weight: 700; opacity: .85; }
  .cbody { position: relative; display: grid; grid-template-columns: repeat(4, 1fr); gap: 8px; padding: 12px; overflow: hidden; background: var(--panel); }
  .cbody .cv { height: 104px; position: relative; z-index: 1; }
  .cbody i { position: absolute; width: 180px; height: 180px; border-radius: 50%; filter: blur(30px); opacity: .55; }
  .b1 { left: -40px; top: -60px; background: var(--arc-rojo); } .b2 { right: -30px; top: -20px; background: var(--arc-azul); } .b3 { left: 120px; bottom: -110px; background: var(--arc-amarillo); }
  .coll.multi .ctab { background: linear-gradient(100deg, var(--arc-rojo), var(--arc-violeta) 50%, var(--arc-azul)); }
  .coll.multi .cbody { background: linear-gradient(120deg, color-mix(in srgb, var(--arc-rojo) 22%, var(--tint-base)), color-mix(in srgb, var(--arc-azul) 22%, var(--tint-base))); }
  .coll.multi .cbody i { display: none; }

  /* Atajos */
  .padbox { width: 360px; height: 224px; }
  .keys { display: flex; align-items: center; gap: var(--s-3); flex-wrap: wrap; justify-content: center; }
  .cap { min-width: 72px; height: 72px; padding: 0 var(--s-4); border-radius: var(--r-s); display: grid; place-items: center; font-size: var(--t-xl); font-weight: 800; color: var(--on); background: var(--gf); box-shadow: inset 0 -5px 0 rgba(0, 0, 0, .18), 0 8px 18px color-mix(in srgb, var(--v1) 35%, transparent); }
  .plus { font-size: var(--t-2xl); font-weight: 800; color: var(--ink-3); }
  .off { font-size: var(--t-l); font-weight: 700; color: var(--ink-2); }
  .mouse { height: 210px; }
  .mb { fill: var(--panel); stroke: var(--line-2); stroke-width: 2.5; }
  .mk { fill: var(--glass-in); stroke: var(--line-2); stroke-width: 2; }
  .mk.on { fill: var(--f1); stroke: var(--f2); stroke-width: 3; filter: drop-shadow(0 0 6px color-mix(in srgb, var(--v1) 70%, transparent)); }

  /* Audio y pantallas */
  .outs { display: flex; flex-direction: column; gap: var(--s-2); width: 360px; }
  .out { display: flex; align-items: center; gap: var(--s-2); height: 42px; padding: 0 var(--s-3); border-radius: var(--r-s); background: var(--panel); font-size: var(--t-m); font-weight: 700; color: var(--ink-2); }
  .out span { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .out.on { color: var(--on); background: var(--gf); }
  .mons { display: flex; align-items: flex-end; gap: var(--s-4); }
  .mon { width: 112px; height: 74px; border-radius: 10px; background: var(--panel); box-shadow: inset 0 0 0 2.5px var(--line-2); display: flex; flex-direction: column; align-items: center; justify-content: center; position: relative; transition: transform 240ms var(--e-bounce), background 200ms; }
  .mon::after { content: ''; position: absolute; bottom: -13px; width: 32px; height: 9px; border-radius: 0 0 6px 6px; background: var(--line-2); }
  .mon b { font-size: var(--t-xl); font-weight: 800; color: var(--ink-2); }
  .mon.on { background: var(--gf); transform: translateY(-4px) scale(1.05); box-shadow: 0 10px 20px color-mix(in srgb, var(--v1) 35%, transparent); } .mon.on b, .mon.on small { color: var(--on); }
  .mon small { font-size: 11px; font-weight: 700; color: var(--ink-3); }
  .cur-pin { position: absolute; right: 7px; top: 6px; width: 16px; height: 16px; color: var(--ink-2); }
  .mon.on .cur-pin { color: var(--on); }
  .cur-pin :global(svg) { width: 16px; height: 16px; }

  /* Meta diaria */
  .goal { position: relative; width: 176px; height: 176px; }
  .goal svg { width: 100%; height: 100%; rotate: -90deg; }
  .goal circle { fill: none; stroke-width: 12; stroke-linecap: round; }
  .goal .tr { stroke: var(--line); } .goal .fl { stroke: var(--v1); transition: stroke-dasharray var(--d-3) var(--e-soft); }
  .gv { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; }
  .gv b { font-size: var(--t-2xl); font-weight: 800; color: var(--ink); } .gv small { font-size: var(--t-s); font-weight: 700; color: var(--ink-2); }

  @media (prefers-reduced-motion: reduce) {
    .waves.on i, .cur-float, .qm-bar i, .frm.gen, .link-line.on::after { animation: none; }
  }
</style>
