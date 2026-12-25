<script lang="ts">
  import { app } from '../../lib/store.svelte';
  import { ic, SET_ICON } from '../../lib/icons';
  import { comboButtons, hotkeyKeys, iconOf, monitorPos, previewOf, type Control } from '../../lib/settingsmeta';
  import { fmtDay } from '../../lib/format';
  import Thumb from '../Thumb.svelte';
  import PreviewPad from './PreviewPad.svelte';
  import { GOAL_COL, type GoalKey } from '../../lib/readgoals';
  import { gm } from '../../lib/gamemode.svelte';
  import { fgGlobal } from '../../lib/framegen.svelte';
  import {
    HAPTIC_INTENSITY_STEPS,
    LIGHTBAR_MODE_DESC,
    LIGHTBAR_MODE_LABEL,
    SENSATION_PROFILES,
    TRIGGER_PRESET_LABEL,
    defaultSelfTestSteps,
    detectHapticIntensity,
    detectSensationProfile,
    formatBatteryLabel,
    lightbarSupportsSpeed,
    nexusOutLabel,
    nexusSummaryBadge,
    nx,
  } from '../../lib/nexus.svelte';
  import type { NexusLightbarMode } from '../../lib/nexus';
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
    theme: 'Las dos a la vez', titles: 'Lista de juegos', shots: 'Capturas de un juego',
    coll: 'Pestaña de una colección', pad: 'Tu mando', keys: 'Tu teclado', mouse: 'Tu ratón', audio: 'Salidas de audio', monitor: 'Tus pantallas', goal: 'Anillo de Inicio',
    sound: 'Respuesta auditiva', fullscreen: 'Ventana del visor', oncursor: 'Arranque inteligente', sgdb: 'Portada · Hero · Logo',
    qm_hold: 'Cierre de emergencia', qm_pause: 'Menú sobre el juego', peek: 'Aviso en pantalla', rumble: 'Respuesta háptica', caponly: 'Captura segura', magpie: 'Escalado Magpie',
    gm_main: 'Recursos al jugar', gm_wall: 'Wallpaper Engine', gm_prio: 'Prioridad segura', gm_relaunch: 'Ciclo de partida', gm_win: 'Estado de Windows', gm_app: 'Acción por proceso',
    fg_gpu: 'Tu tarjeta gráfica', fg_mon: 'Telemetría real', fg_ls: 'Cadencia LSFG', fg_opti: 'Paquete verificado',
    nx_overview: 'Tus mandos', nx_drivers: 'Salud de drivers', nx_route: 'Ruta del mando', nx_lifecycle: 'Ciclo de vida e IPC',
    conn_net: 'Red local', conn_dev: 'Dispositivo emparejado', conn_pair: 'Emparejamiento', conn_cursor: 'Pantalla en la tablet',
    lib_tree: 'Todo en un sitio', lib_hidden: 'Juegos ocultos', lib_saves: 'Historial de partidas', lib_backup: 'Archivo de copia', lib_input: 'Periféricos', anki: 'Tarjeta en Anki',
    stalled: 'Tarjeta al arrancar', autoplay: 'Flujo automático',
    nt_acc: 'Historial de Switch', nt_min: 'Filtro de importación', nt_album: 'Álbum Switch',
    about_upd: 'Versión del visor', about_tray: 'Bandeja de Windows',
  };
</script>

<div class="pv">
  <div class="pv-cap">
    <span class="pv-cap-txt">{#if kind !== 'plain'}<i class="live"></i>Vista previa · {caption[kind] ?? 'Ajuste'}{:else}Detalles{/if}</span>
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
      {@const ext = app.config.magpieBackend === 'external'}
      <div class="split-box">
        <div class="split-half orig" class:hi={src}>Original · {ext ? 'Externo' : 'Integrado'}</div>
        <div class="split-half up" class:hi={!src}>Escalada · {app.magpieStatus?.cunny ? 'CuNNy2' : 'Anime4K'}</div>
      </div>

    {:else if kind === 'gm_main'}
      {@const on = app.config.gameMode?.enabled ?? true}
      <div class="card-stack">
        <div class="pcard"><b>Juego actual</b><span class="pv-chip" class:on={on}>{on ? 'Prioridad +' : 'Sin cambios'}</span></div>
        <div class="pcard"><b>Programas de fondo</b><span class="pv-chip" class:ok={on}>{on ? (gmTotalMb ? `~${gmTotalMb} MB vigilados` : 'Controlados') : 'Sin tocar'}</span></div>
        <div class="pcard col">
          <div class="pcard-row"><span>Margen libre</span><span>{on ? '86 %' : '62 %'}</span></div>
          <div class="meter"><i style="width:{on ? 86 : 62}%"></i></div>
        </div>
      </div>

    {:else if kind === 'gm_wall'}
      {@const on = app.config.gameMode?.stopWallpaper ?? true}
      <div class="card-stack">
        <div class="pcard"><b>Wallpaper Engine</b><span class="pv-chip" class:ok={on}>{on ? 'Detenido al jugar' : 'Sigue animado'}</span></div>
        <div class="pcard"><span>{on ? 'Libera ~600 MB RAM y ~600 MB VRAM; vuelve al salir.' : 'Sigue consumiendo GPU durante la partida.'}</span></div>
      </div>

    {:else if kind === 'gm_prio'}
      {@const on = app.config.gameMode?.boostGame ?? true}
      <div class="card-stack">
        {#each [['Baja', false, false], ['Normal', !on, false], ['Por encima (segura)', on, false], ['Alta (evitada)', false, true]] as [n, a, dim] (n)}
          <div class="pcard compact" class:dim={dim}><b>{n}</b><span class="pv-chip" class:on={a}>{a ? 'Activa' : dim ? 'Protege audio' : '—'}</span></div>
        {/each}
      </div>

    {:else if kind === 'gm_relaunch'}
      {@const on = app.config.gameMode?.relaunchClosed ?? true}
      <div class="card-stack">
        <div class="pcard"><b>1 · Al abrir el juego</b><span class="pv-chip">Cierre amable</span></div>
        <div class="pcard"><b>2 · Al cerrar el juego</b><span class="pv-chip" class:on={on}>{on ? 'Reabre solos' : 'Siguen cerrados'}</span></div>
      </div>

    {:else if kind === 'gm_win'}
      <div class="card-stack">
        <div class="pcard"><b>Modo Juego de Windows</b><span class="pv-chip" class:ok={gm.win?.gameModeEnabled === true}>{gm.win?.gameModeEnabled === true ? 'Activado' : gm.win?.gameModeEnabled === false ? 'Desactivado' : 'Comprobar'}</span></div>
        <div class="pcard"><b>No molestar</b><span class="pv-chip" class:on={gm.win?.quietNotifications}>{gm.win ? (gm.win.quietNotifications ? 'Silenciadas' : 'Activas') : '—'}</span></div>
        <div class="pcard"><b>Procesos detectados</b><span class="pv-chip">{gm.candidates.length}</span></div>
      </div>

    {:else if kind === 'gm_app' && gmApp}
      <div class="card-stack">
        <div class="pcard"><b>{gmApp.name}{gmApp.ramTxt ? ` · ${gmApp.ramTxt}` : ''}</b><span class="pv-chip {gmApp.lvCls}">{gmApp.lvLabel}</span></div>
        <div class="pcard"><span>{gmApp.lvDesc}</span></div>
      </div>

    {:else if kind === 'fg_gpu'}
      <div class="card-stack">
        <div class="pcard"><b>{fgGpu ? fgGpu.name : 'Tarjeta gráfica DXGI'}</b><span class="pv-chip on">{fgVramGb ? `${fgVramGb} GB VRAM` : 'Detectando'}</span></div>
        <div class="pcard col">
          <div class="pcard-row"><span>HAGS en Windows</span><span>{fgGlobal.hw?.hagsEnabled === true ? 'Activado' : fgGlobal.hw?.hagsEnabled === false ? 'SpoofHAGS auto' : 'Por defecto'}</span></div>
          <div class="meter"><i style="width:{fgGlobal.hw?.hagsEnabled === false ? 55 : 78}%"></i></div>
        </div>
      </div>

    {:else if kind === 'fg_mon'}
      <div class="card-stack">
        <div class="pcard"><b>{fgMon ? `${fgMon.width}×${fgMon.height} · ${fgMon.refreshHz} Hz` : 'Monitor objetivo'}</b><span class="pv-chip ok">{fgMon ? `${fgMon.vrrSupported ? 'VRR' : 'Sin VRR'} · ${fgMon.hdrActive ? 'HDR' : 'SDR'}` : 'Leyendo'}</span></div>
        <div class="pcard"><b>Cálculo automático</b><span class="pv-chip on">{Math.floor(fgCap / 2)} → {fgCap} FPS · Flow {fgFlow}</span></div>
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
        <div class="pcard"><b>OptiScaler {opti ? opti.version : 'oficial'}</b><span class="pv-chip" class:ok={!!opti}>{opti ? 'SHA-256 OK' : 'Sin descargar'}</span></div>
        <div class="pcard"><b>Inyección limpia</b><span class="pv-chip on">dxgi.dll · HUDfix</span></div>
      </div>

    {:else if kind === 'nx_overview'}
      {@const eng = nx.engine}
      {@const alive = !!eng?.engineRunning}
      {@const drvBadge = nexusSummaryBadge(nx.drivers)}
      {@const first = nx.controllers[0] ?? null}
      {@const extraCount = Math.max(0, nx.controllers.length - 1)}
      {@const defMode = app.config.nexusDefaultMode ?? 'immersive'}
      {@const modeTxt = defMode === 'native' ? 'Nativo directo' : defMode === 'playstation' ? 'PlayStation / DSX' : 'Inmersivo'}
      <div class="nx-ov">
        <div class="nx-ov-bar">
          <span class="pv-chip" class:ok={alive} class:warn={!alive}>
            {alive ? 'Motor activo' : 'Motor detenido'}
          </span>
          <span class="pv-chip" class:ok={drvBadge.tone === 'ok'} class:warn={drvBadge.tone === 'warn'} class:bad={drvBadge.tone === 'bad'}>
            {drvBadge.text}
          </span>
          {#if extraCount > 0}
            <span class="pv-chip on">+{extraCount} más</span>
          {/if}
        </div>

        {#if first}
          {@const bars = first.battery >= 88 ? 4 : first.battery >= 62 ? 3 : first.battery >= 36 ? 2 : first.battery >= 12 ? 1 : 0}
          <div class="nx-ov-hero" style="--pad-light:{first.lightbarHex || 'var(--v1)'}">
            <div class="nx-ov-glow" aria-hidden="true"></div>
            <div class="nx-ov-top">
              <div class="nx-ov-ico">{@html I('pad')}</div>
              <div class="nx-ov-id">
                <b>{first.displayName}</b>
                <small>
                  {first.connectionType === 'BT' ? 'Bluetooth' : 'USB'}
                  · Ranura {first.slot + 1} · {nexusOutLabel(first.outputType)}
                  {#if first.pollRateHz} · {first.pollRateHz} Hz{/if}
                </small>
              </div>
            </div>
            <div class="nx-ov-stats">
              <div class="nx-ov-cell">
                <small>Batería real</small>
                <span class="nx-ov-bat" class:low={first.battery <= 20 && !first.charging} class:chg={first.charging}>
                  <span class="nx-ov-bars" aria-hidden="true">
                    <i class:on={bars >= 1}></i>
                    <i class:on={bars >= 2}></i>
                    <i class:on={bars >= 3}></i>
                    <i class:on={bars >= 4}></i>
                  </span>
                  <b>{formatBatteryLabel(first)}</b>
                </span>
              </div>
              <div class="nx-ov-cell">
                <small>Perfil activo</small>
                <b>{first.activeProfile || 'Default'}</b>
              </div>
            </div>
          </div>
        {:else}
          <div class="nx-ov-empty">
            <span class="nx-ov-eico">{@html I('pad')}</span>
            <b>Sin mandos conectados</b>
            <small>Enchufa tu DualSense, DS4 o Switch por USB o conéctalo por Bluetooth.</small>
          </div>
        {/if}

        <div class="nx-ov-foot">
          <span>Modo en Juegos PC</span>
          <b>{modeTxt}</b>
        </div>
      </div>

    {:else if kind === 'nx_drivers'}
      {@const d = nx.drivers}
      <div class="card-stack">
        <div class="pcard">
          <b>Alia5 VIIPER</b>
          <span class="pv-chip" class:ok={!!d?.viiperRunning} class:bad={!!d?.citrixConflict} class:warn={!!d && !d.citrixConflict && !d.viiperRunning}>
            {!d ? 'Comprobando…' : d.citrixConflict ? 'Conflicto Citrix' : d.viiperRunning ? 'Activo' : d.viiperVerified ? 'Detenido' : 'Falta'}
          </span>
        </div>
        <div class="pcard">
          <b>usbip-win2</b>
          <span class="pv-chip" class:ok={!!d?.usbipReady} class:warn={!!d && !d.usbipReady}>
            {!d ? '…' : d.usbipRebootRequired ? 'Reiniciar PC' : d.usbipReady ? (d.usbipVersion || 'Listo') : 'Falta'}
          </span>
        </div>
        <div class="pcard">
          <b>HidHide + Steam</b>
          <span class="pv-chip" class:ok={!!d?.hidHideInstalled && !!d?.hidePhysicalEnabled} class:on={!!d && !d.hidHideInstalled}>
            {!d ? '…' : d.hidHideInstalled ? (d.hidePhysicalEnabled ? 'Activo' : 'Pausado') : 'Recomendado'}
          </span>
        </div>
        <div class="pcard">
          <b>FakerInput</b>
          <span class="pv-chip" class:ok={!!d?.fakerInputInstalled}>
            {!d ? '…' : d.fakerInputInstalled ? (d.fakerInputVersion || 'Instalado') : 'Opcional'}
          </span>
        </div>
      </div>

    {:else if kind === 'nx_lifecycle'}
      {@const eng = nx.engine}
      {@const alive = !!eng?.sidecarRunning}
      {@const recState = eng?.recoveryState ?? (alive ? 'ok' : 'stopped')}
      {@const recCount = eng?.recoveryCount ?? 0}
      {@const recMax = eng?.maxRecoveries ?? 3}
      {@const lat = eng?.ipcLatencyMs ?? nx.selftest?.latencyMs ?? null}
      {@const latTxt = lat != null ? `${lat.toFixed(1).replace('.', ',')} ms` : (alive ? 'OK' : '—')}
      {@const upSec = Math.floor((eng?.uptimeMs ?? 0) / 1000)}
      {@const upTxt = !alive ? '0 s' : upSec >= 3600 ? `${Math.floor(upSec / 3600)} h` : upSec >= 60 ? `${Math.floor(upSec / 60)} min` : `${upSec} s`}
      {@const steps = nx.selftestSteps.length ? nx.selftestSteps : defaultSelfTestSteps()}
      {@const isBad = recState === 'failed'}
      {@const isWarn = recState === 'recovered' || recState === 'recovering'}
      {@const testing = nx.busy === 'selftest' || nx.busy === 'restart'}
      <div class="nx-lc">
        <div class="nx-pipe-box">
          <div class="nx-pipe-nodes">
            <div class="nx-pnode">
              <span class="nx-pico">{@html I('pc')}</span>
              <b>Visor</b>
              <small>Supervisor Rust</small>
            </div>
            <div class="nx-lanes">
              <div class="nx-lane">
                <div class="nx-llbl"><span>RPC · Named Pipe</span><span>{alive ? latTxt : 'Cerrado'}</span></div>
                <div class="nx-lbar"><div class="nx-lfill" class:pulse={alive && !isBad} class:warn={isWarn} class:bad={isBad}></div></div>
              </div>
              <div class="nx-lane">
                <div class="nx-llbl"><span>Eventos push</span><span>{eng?.eventPipeConnected ? 'Suscrito' : alive ? 'Enlazando' : 'Inactivo'}</span></div>
                <div class="nx-lbar"><div class="nx-lfill" class:pulse={!!eng?.eventPipeConnected && !isBad} class:warn={isWarn} class:bad={isBad}></div></div>
              </div>
            </div>
            <div class="nx-pnode" class:warn={isWarn} class:bad={isBad}>
              <span class="nx-pico">{@html I('pad')}</span>
              <b>Sidecar C#</b>
              <small>Nexus {eng?.engineVersion || '1.0.2'}</small>
            </div>
          </div>
          <div class="nx-pmeta">
            <div class="nx-mcell"><small>PID</small><b>{alive && eng?.pid ? eng.pid : '—'}</b></div>
            <div class="nx-mcell"><small>Encendido</small><b>{upTxt}</b></div>
            <div class="nx-mcell"><small>Recuperaciones</small><b>{recCount} / {recMax}</b></div>
          </div>
        </div>

        <div class="nx-suite">
          <div class="nx-shead">
            <b>Suite de comprobación segura</b>
            <span class="pv-chip" class:ok={!!nx.selftest?.ok && !testing} class:warn={!!nx.selftest && !nx.selftest.ok && !testing} class:on={testing}>
              {testing
                ? (nx.busy === 'restart' ? 'Reiniciando…' : 'Comprobando…')
                : nx.selftest
                  ? `${nx.selftest.passed}/${nx.selftest.total} · ${(nx.selftest.totalMs / 1000).toFixed(1).replace('.', ',')} s`
                  : alive ? `En línea · ${latTxt}` : 'Sin probar'}
            </span>
          </div>
          {#each steps as st, i (st.id)}
            <div class="nx-srow">
              <span class="nx-sl">
                <span class="nx-sdot" class:ok={st.status === 'ok'} class:run={st.status === 'run'} class:warn={st.status === 'warn'} class:bad={st.status === 'bad'}>
                  {st.status === 'ok' ? '✓' : st.status === 'bad' ? '✕' : st.status === 'warn' ? '!' : st.status === 'run' ? '•' : i + 1}
                </span>
                <span class="nx-stxt">{st.label}</span>
              </span>
              <span class="nx-sms">
                {st.status === 'run'
                  ? '…'
                  : st.status === 'pending'
                    ? '—'
                    : st.durationMs >= 1000
                      ? `${(st.durationMs / 1000).toFixed(1).replace('.', ',')} s`
                      : `${st.durationMs < 10 ? st.durationMs.toFixed(1).replace('.', ',') : Math.round(st.durationMs)} ms`}
              </span>
            </div>
          {/each}
        </div>
      </div>

    {:else if kind === 'nx_lightbar'}
      {@const cfg = nx.lightbar}
      {@const m = (cfg?.mode ?? 'auto') as NexusLightbarMode}
      {@const br = Math.round(cfg?.brightness ?? 100)}
      {@const sp = cfg?.speed ?? 1.0}
      {@const isPass = m === 'passthru'}
      {@const isRb = !nx.lightbarFlashingHex && (m === 'rainbow' || (m === 'auto' && (cfg?.context ?? 'home') === 'home'))}
      {@const isBr = !nx.lightbarFlashingHex && m === 'breathing'}
      {@const col = nx.lightbarFlashingHex || `rgb(${cfg?.r ?? 0}, ${cfg?.g ?? 160}, ${cfg?.b ?? 216})`}
      {@const dur = Math.max(0.45, 3.2 / Math.max(0.25, sp)).toFixed(2)}
      <div class="nx-lb" style="--lb-col:{col};--lb-op:{isPass ? 0.45 : Math.max(0.24, br / 100)};--lb-dur:{dur}s">
        <div class="nx-lb-stage">
          <div class="nx-lb-glow" class:rainbow={isRb} class:breath={isBr} class:flash={!!nx.lightbarFlashingHex} class:pass={isPass} aria-hidden="true"></div>
          <div class="nx-lb-shell" aria-hidden="true">
            <span class="nx-lb-tube" class:rainbow={isRb} class:breath={isBr} class:flash={!!nx.lightbarFlashingHex} class:pass={isPass}></span>
            <span class="nx-lb-pad"></span>
            <span class="nx-lb-tube" class:rainbow={isRb} class:breath={isBr} class:flash={!!nx.lightbarFlashingHex} class:pass={isPass}></span>
          </div>
          <div class="nx-lb-mode">
            <b>{LIGHTBAR_MODE_LABEL[m] ?? m}</b>
            <small>{LIGHTBAR_MODE_DESC[m] ?? ''}</small>
          </div>
        </div>
        <div class="nx-lb-stats">
          <div class="nx-ov-cell">
            <small>Brillo</small>
            <b>{isPass ? 'Del juego' : `${br}%`}</b>
          </div>
          <div class="nx-ov-cell">
            <small>Velocidad</small>
            <b>{lightbarSupportsSpeed(m) ? `${sp.toFixed(sp % 1 === 0 ? 0 : 1).replace('.', ',')}×` : 'Fija'}</b>
          </div>
        </div>
        <div class="nx-ov-foot">
          <span>Destellos automáticos</span>
          <b>Captura · Logros · Batería</b>
        </div>
      </div>

    {:else if kind === 'nx_sensations'}
      {@const profId = detectSensationProfile(nx.triggers, nx.haptics)}
      {@const prof = SENSATION_PROFILES.find((p) => p.id === profId)}
      {@const hId = detectHapticIntensity(nx.haptics)}
      {@const hOpt = HAPTIC_INTENSITY_STEPS.find((s) => s.id === hId)}
      {@const tlLabel = TRIGGER_PRESET_LABEL[nx.triggers.enabled ? nx.triggers.presetId : 'native'] ?? 'Personalizado'}
      {@const lForce = nx.triggers.enabled && nx.triggers.leftActive ? nx.triggers.left.forcePercent : 0}
      {@const rForce = nx.triggers.enabled && nx.triggers.rightActive ? nx.triggers.right.forcePercent : 0}
      <div class="nx-lb">
        <div class="nx-sn-stage">
          <div class="nx-sn-trigs" aria-hidden="true">
            <div class="nx-sn-t">
              <span>L2</span>
              <div class="nx-sn-bar"><i style="width:{lForce}%"></i></div>
            </div>
            <div class="nx-sn-t">
              <span>R2</span>
              <div class="nx-sn-bar"><i style="width:{rForce}%"></i></div>
            </div>
          </div>
          <div class="nx-lb-mode">
            <b>{prof ? prof.label : 'Personalizado'}</b>
            <small>{prof ? prof.sub : `${tlLabel} · Audio Haptics ${nx.haptics.enabled ? `${nx.haptics.gainPercent}%` : 'apagado'}`}</small>
          </div>
        </div>
        <div class="nx-lb-stats">
          <div class="nx-ov-cell">
            <small>Gatillos L2 / R2</small>
            <b>{tlLabel}</b>
          </div>
          <div class="nx-ov-cell">
            <small>Háptica HD</small>
            <b>{hOpt?.label ?? 'Apagada'}</b>
          </div>
        </div>
        <div class="nx-ov-foot">
          <span>2 niveles</span>
          <b>Sencillo · Modo avanzado</b>
        </div>
      </div>

    {:else if kind === 'nx_route'}
      {@const nat = nx.native}
      {@const bridge = app.config.nexusPadBridge ?? true}
      {@const defMode = app.config.nexusDefaultMode ?? 'immersive'}
      <div class="card-stack">
        <div class="pcard">
          <div>
            <b>{nat?.dualSenseConnected ? (nat.dualSenseModel || 'DualSense físico') : 'DualSense físico'}</b>
            <small>{nat?.dualSenseConnected ? (nat.connectionType === 'BT' ? 'Conectado por Bluetooth' : 'Conectado por USB') : 'Conecta un mando para verlo en vivo'}</small>
          </div>
          <span class="pv-chip" class:ok={!!nat?.dualSenseConnected}>
            {nat?.dualSenseConnected ? (nat.connectionType === 'BT' ? 'BT' : 'USB') : 'En espera'}
          </span>
        </div>
        <div class="pcard">
          <div>
            <b>Puente compartido pad.rs</b>
            <small>Sin bloquear al juego · sin doble pulsación</small>
          </div>
          <span class="pv-chip" class:ok={bridge} class:warn={!bridge}>{bridge ? 'Activo' : 'Solo XInput'}</span>
        </div>
        <div class="pcard">
          <div>
            <b>Modo por defecto (Juegos PC)</b>
            <small>{defMode === 'native' ? 'Libera HidHide y VIIPER al lanzar' : defMode === 'playstation' ? 'DualSense virtual + puente pad.rs' : 'Xbox 360 + efectos Nexus'}</small>
          </div>
          <span class="pv-chip on">{defMode === 'native' ? 'Nativo' : defMode === 'playstation' ? 'PS / DSX' : 'Inmersivo'}</span>
        </div>
        <div class="pcard">
          <div>
            <b>Al cerrar el juego</b>
            <small>Restaura HidHide y checkpoint seguro</small>
          </div>
          <span class="pv-chip ok">Auto</span>
        </div>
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
          <span class="pv-chip ok">{connCur || clientMode ? 'Emparejado' : 'Listo'}</span>
        </div>
        <div class="pcard"><b>Streaming Apollo / Moonlight</b><span class="pv-chip on">{connView.apollo?.installed ? 'Disponible' : 'Listo'}</span></div>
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
        <div class="pcard"><b>Al cerrar el juego</b><span class="pv-chip" class:on={app.config.savesAuto}>{app.config.savesAuto ? 'Automática' : 'Desactivada'}</span></div>
        <div class="pcard"><b>Antes del jefe final</b><span class="pv-chip ok">Fijada</span></div>
      </div>

    {:else if kind === 'lib_backup'}
      <div class="card-stack">
        <div class="pcard"><b>visor-copia.zip</b><span class="pv-chip on">{app.backupMedia ? 'Con medios' : 'Solo datos'}</span></div>
        <div class="pcard"><span>visor.db · config.json{app.backupMedia ? ' · Glosario/' : ''}</span></div>
      </div>

    {:else if kind === 'lib_input'}
      <div class="card-stack">
        <div class="pcard"><b>Ratón en partida</b><span class="pv-chip" class:on={app.config.inputMouse}>{app.config.inputMouse ? 'Activo' : 'Desactivado'}</span></div>
        <div class="pcard"><b>Teclado en partida</b><span class="pv-chip" class:on={app.config.inputKeys}>{app.config.inputKeys ? 'Activo' : 'Desactivado'}</span></div>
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
        <div class="pcard"><b>Juego en «Jugando»</b><span class="pv-chip warn">Hace {stalledDays + 5} d</span></div>
        <div class="pcard"><span>Acción: <b>{stalledAct}</b></span><span class="pv-chip on">{stalledDays} días</span></div>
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
          <div class="pcard compact" class:dim={!pass}><b>{n}</b><span class="pv-chip" class:ok={pass}>{(m as number) < 60 ? `${m} min` : `${((m as number) / 60).toFixed(1).replace('.', ',')} h`}</span></div>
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
        <div class="pcard"><b>Visor de capturas</b><span class="pv-chip on">{up.phase === 'available' && up.version ? `Nueva ${up.version}` : 'Actualizado'}</span></div>
        <div class="pcard"><b>{id === 'quit' ? 'Cierre completo' : 'Estado'}</b><span class="pv-chip" class:ok={up.phase === 'available' || up.phase === 'none'}>{id === 'quit' ? (value || 'Cierra visor y bandeja') : up.phase === 'checking' ? 'Consultando GitHub…' : up.phase === 'available' ? 'Lista para instalar' : up.phase === 'none' ? 'Estás al día' : 'Sin comprobar'}</span></div>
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
    <div class="state" class:on={ctl.on}><i></i><span>{ctl.on ? 'Activado' : 'Desactivado'}{#if ctl.extra} · {ctl.extra}{/if}</span></div>
  {:else if value && ctl.kind !== 'seg'}
    <div class="state val">{value}</div>
  {/if}
  <p class="desc">{desc}</p>
  <div class="pv-foot">Foco actual: <b>{zone === 'menu' ? 'Categorías (riel)' : 'Ajustes (lista)'}</b> · Usa ↑↓←→ o clic</div>
</div>

<style>
  .pv { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .pv-cap { display: flex; align-items: center; gap: var(--s-2); font-size: var(--t-s); font-weight: 800; letter-spacing: .04em; text-transform: uppercase; color: var(--ink-2); }
  .pv-cap-txt { display: inline-flex; align-items: center; gap: var(--s-2); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .live { width: 8px; height: 8px; border-radius: 50%; background: var(--ok); box-shadow: 0 0 0 3px color-mix(in srgb, var(--ok) 25%, transparent); flex: none; }
  .pv-tag { margin-left: auto; flex: none; white-space: nowrap; font-size: 11px; padding: 2px 9px; border-radius: var(--r-pill); background: color-mix(in srgb, var(--v1) 16%, transparent); color: var(--f1); }
  :global(#stage[data-theme="dark"]) .pv-tag,
  :global(#stage[data-theme="dark"]) .state.val,
  :global(#stage[data-theme="dark"]) .pv-foot b { color: var(--g1); }
  .box { position: relative; flex: none; height: 256px; margin: var(--s-3) 0 var(--s-4); border-radius: var(--r-m); overflow: hidden; background: var(--glass-in); box-shadow: inset 0 0 0 1px var(--line); display: grid; place-items: center; padding: 14px; }
  .box.plain { height: 120px; }
  h4 { margin: 0 0 var(--s-2); font-size: var(--t-xl); font-weight: 800; color: var(--ink); }
  .state { align-self: flex-start; display: flex; align-items: center; gap: var(--s-2); min-height: 30px; padding: 4px 14px; border-radius: var(--r-pill); background: var(--glass-chip); box-shadow: inset 0 0 0 1px var(--line); font-size: var(--t-s); font-weight: 700; color: var(--ink-2); margin-bottom: var(--s-3); max-width: 100%; line-height: 1.25; }
  .state i { width: 10px; height: 10px; border-radius: 50%; background: var(--ink-3); flex: none; }
  .state.on { color: var(--ink); } .state.on i { background: var(--v1); box-shadow: 0 0 0 3px color-mix(in srgb, var(--v1) 30%, transparent); }
  .state.val { color: var(--f1); font-weight: 800; }
  .desc { margin: 0; font-size: var(--t-m); font-weight: 500; line-height: 1.4; color: var(--ink-2); overflow-y: auto; max-height: 140px; padding-right: 4px; }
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
  .pv-chip { margin-left: auto; display: inline-flex; align-items: center; height: auto; min-height: 22px; padding: 3px 9px; border-radius: var(--r-pill); font-size: 11px; font-weight: 800; background: var(--glass-in); color: var(--ink-2); white-space: nowrap; flex: none; cursor: default; box-shadow: none; }
  .pv-chip.on { background: var(--gf); color: var(--on); }
  .pv-chip.ok { background: color-mix(in srgb, var(--ok) 20%, transparent); color: var(--ok); }
  .pv-chip.warn { background: color-mix(in srgb, var(--warn) 22%, transparent); color: var(--amk); }
  .pv-chip.bad { background: color-mix(in srgb, var(--bad) 20%, transparent); color: var(--bad); }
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
  .node { width: 96px; height: 76px; padding: 0 6px; border-radius: 18px; background: var(--panel); box-shadow: var(--sh-2), inset 0 0 0 1px var(--line); display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 4px; font-size: 11px; font-weight: 800; color: var(--ink); transition: opacity 220ms; }
  .node span { max-width: 84px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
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
  .pin-digits span { width: 34px; height: 46px; border-radius: 10px; background: var(--panel); box-shadow: inset 0 0 0 2px color-mix(in srgb, var(--v1) 45%, transparent); display: grid; place-items: center; font: 900 22px ui-monospace, Consolas, monospace; color: var(--ink); }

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
  .tray-ico { width: 28px; height: 28px; border-radius: 8px; background: var(--gf); display: grid; place-items: center; color: var(--on); box-shadow: 0 0 12px color-mix(in srgb, var(--v1) 60%, transparent); transition: opacity 220ms, filter 220ms; }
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
  .sgrid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 6px; width: 100%; margin-bottom: 28px; }
  .sgrid .sh, .srow .sh { height: 52px; }
  .sdays { display: flex; flex-direction: column; gap: 4px; width: 100%; margin-bottom: 28px; }
  .sday { font-size: var(--t-s); font-weight: 800; color: var(--ink-2); }
  .srow { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 6px; width: 100%; }

  /* Colecciones */
  .coll { width: 100%; max-width: 372px; border-radius: var(--r-s); overflow: hidden; box-shadow: 0 6px 16px rgba(0, 0, 0, .14); }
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
  .mons { display: flex; align-items: flex-end; justify-content: center; flex-wrap: wrap; gap: var(--s-3); width: 100%; }
  .mon { flex: 1 1 82px; max-width: 112px; min-width: 64px; height: 74px; border-radius: 10px; background: var(--panel); box-shadow: inset 0 0 0 2.5px var(--line-2); display: flex; flex-direction: column; align-items: center; justify-content: center; position: relative; transition: transform 240ms var(--e-bounce), background 200ms; }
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

  /* Portada viva de Motor de mandos (PYP-3) */
  .nx-ov { width: 100%; display: flex; flex-direction: column; gap: var(--s-3); }
  .nx-ov-bar { display: flex; flex-wrap: wrap; align-items: center; gap: var(--s-2); }
  .nx-ov-hero {
    position: relative; overflow: hidden; padding: var(--s-4);
    border-radius: var(--r-m); background: var(--panel);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--pad-light) 38%, var(--line));
    display: flex; flex-direction: column; gap: var(--s-3);
  }
  .nx-ov-glow {
    position: absolute; left: 0; top: 0; bottom: 0; width: 6px;
    background: var(--pad-light);
    box-shadow: 0 0 18px 2px color-mix(in srgb, var(--pad-light) 65%, transparent);
  }
  .nx-ov-top { display: flex; align-items: center; gap: var(--s-3); padding-left: var(--s-2); }
  .nx-ov-ico {
    width: 44px; height: 44px; border-radius: var(--r-s); flex: none;
    display: grid; place-items: center; background: var(--gv); color: var(--on);
    box-shadow: inset 0 1.5px 0 rgba(255, 255, 255, .45);
  }
  .nx-ov-ico :global(svg) { width: var(--i-l); height: var(--i-l); filter: drop-shadow(0 1px 1.5px rgba(0, 0, 0, .28)); }
  .nx-ov-id { min-width: 0; flex: 1; display: flex; flex-direction: column; gap: 2px; }
  .nx-ov-id b { font: 800 var(--t-l)/1.2 var(--round); color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .nx-ov-id small { font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); }
  .nx-ov-stats { display: grid; grid-template-columns: 1fr 1fr; gap: var(--s-2); padding-left: var(--s-2); }
  .nx-ov-cell {
    padding: var(--s-2) var(--s-3); border-radius: var(--r-s); background: var(--glass-in);
    box-shadow: inset 0 0 0 1px var(--line); display: flex; flex-direction: column; gap: var(--s-1); min-width: 0;
  }
  .nx-ov-cell small { font: 800 var(--t-xs)/1 var(--round); text-transform: uppercase; letter-spacing: .05em; color: var(--ink-2); }
  .nx-ov-cell b { font: 800 var(--t-m)/1.15 var(--round); color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .nx-ov-bat { display: inline-flex; align-items: center; gap: var(--s-2); color: var(--ink); }
  .nx-ov-bat.low { color: var(--bad); }
  .nx-ov-bat.chg { color: var(--ok); }
  .nx-ov-bars { display: inline-flex; gap: 2px; align-items: flex-end; height: 13px; flex: none; }
  .nx-ov-bars i { width: 4px; height: 100%; border-radius: 2px; background: var(--line-2); display: block; }
  .nx-ov-bars i.on { background: currentColor; }
  .nx-ov-empty {
    padding: var(--s-5) var(--s-4); border-radius: var(--r-m); background: var(--panel);
    box-shadow: inset 0 0 0 1px var(--line);
    display: flex; flex-direction: column; align-items: center; text-align: center; gap: var(--s-2);
  }
  .nx-ov-eico { color: var(--ink-3); display: grid; place-items: center; }
  .nx-ov-eico :global(svg) { width: 40px; height: 40px; }
  .nx-ov-empty b { font: 800 var(--t-l)/1.2 var(--round); color: var(--ink); }
  .nx-ov-empty small { font: 500 var(--t-s)/1.35 var(--round); color: var(--ink-2); max-width: 280px; }
  .nx-ov-foot {
    display: flex; align-items: center; justify-content: space-between; gap: var(--s-2);
    padding: var(--s-2) var(--s-3); border-radius: var(--r-s);
    background: var(--panel); box-shadow: inset 0 0 0 1px var(--line);
    font: 700 var(--t-s)/1.2 var(--round); color: var(--ink-2);
  }
  .nx-ov-foot b { color: var(--f1); font-weight: 800; }
  :global(#stage[data-theme="dark"]) .nx-ov-foot b { color: var(--g1); }

  /* Vista previa viva de barra de luz (PYP-5) */
  .nx-lb { width: 100%; display: flex; flex-direction: column; gap: var(--s-2); }
  .nx-lb-stage {
    position: relative; overflow: hidden; padding: var(--s-3);
    border-radius: var(--r-m); background: var(--panel);
    box-shadow: inset 0 0 0 1px var(--line);
    display: flex; flex-direction: column; align-items: center; gap: var(--s-2); text-align: center;
  }
  .nx-lb-glow {
    position: absolute; left: 24px; right: 24px; top: 14px; height: 48px; border-radius: var(--r-pill);
    background: var(--lb-col); opacity: calc(var(--lb-op) * .24); filter: blur(18px);
    pointer-events: none; transition: background var(--d-2) var(--e-soft);
  }
  .nx-lb-glow.pass { opacity: 0; }
  .nx-lb-shell {
    position: relative; z-index: 1; display: flex; align-items: center; gap: var(--s-2);
    padding: 6px 14px; border-radius: var(--r-pill);
    background: var(--glass-chip); box-shadow: inset 0 0 0 1px var(--line-2);
  }
  .nx-lb-pad {
    width: 112px; height: 34px; border-radius: 10px;
    background: color-mix(in srgb, var(--ink) 8%, var(--tint-base));
    box-shadow: inset 0 1px 3px rgba(0, 0, 0, .14), inset 0 0 0 1px var(--line);
  }
  .nx-lb-tube {
    width: 44px; height: 8px; border-radius: var(--r-pill);
    background: var(--lb-col); opacity: var(--lb-op);
    box-shadow: 0 0 14px 2px color-mix(in srgb, var(--lb-col) 75%, transparent);
    transition: background var(--d-2) var(--e-soft), opacity var(--d-2) var(--e-soft);
  }
  .nx-lb-tube.pass { background: repeating-linear-gradient(90deg, var(--ink-3) 0 6px, transparent 6px 12px); box-shadow: none; }
  .nx-lb-tube.rainbow, .nx-lb-glow.rainbow { background: var(--rby); background-size: 200% 100%; animation: nx-lb-rb var(--lb-dur) linear infinite; }
  .nx-lb-tube.breath, .nx-lb-glow.breath { animation: nx-lb-breath var(--lb-dur) ease-in-out infinite; }
  .nx-lb-tube.flash, .nx-lb-glow.flash { animation: nx-lb-flash 420ms ease-in-out 3; }
  @keyframes nx-lb-rb { from { background-position: 0% 50%; } to { background-position: 200% 50%; } }
  @keyframes nx-lb-breath { 0%, 100% { opacity: .16; } 50% { opacity: var(--lb-op); } }
  @keyframes nx-lb-flash { 0%, 100% { opacity: 1; } 50% { opacity: .15; } }
  .nx-lb-mode { display: flex; flex-direction: column; gap: 2px; position: relative; z-index: 1; }
  .nx-lb-mode b { font: 800 var(--t-l)/1.2 var(--round); color: var(--ink); }
  .nx-lb-mode small { font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); }
  .nx-lb-stats { display: grid; grid-template-columns: 1fr 1fr; gap: var(--s-2); }
  .nx-sn-stage {
    padding: 14px 14px 12px; border-radius: var(--r-m);
    background: var(--panel); box-shadow: inset 0 0 0 1px var(--line);
    display: flex; flex-direction: column; align-items: center; gap: 10px; text-align: center;
  }
  .nx-sn-trigs { width: 100%; display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  .nx-sn-t { display: flex; flex-direction: column; gap: 4px; text-align: left; }
  .nx-sn-t span { font: 800 var(--t-xs)/1 var(--round); color: var(--ink-2); letter-spacing: .04em; }
  .nx-sn-bar { height: 7px; border-radius: var(--r-pill); background: var(--glass-chip); box-shadow: inset 0 0 0 1px var(--line); overflow: hidden; }
  .nx-sn-bar i { display: block; height: 100%; border-radius: var(--r-pill); background: var(--gv); transition: width var(--d-2) var(--e-soft); }

  /* Ciclo de vida e IPC (MDM-4 · Pulso de canal vivo) */
  .nx-lc { width: 100%; height: 100%; overflow-y: auto; display: flex; flex-direction: column; gap: 5px; padding-right: 2px; }
  .nx-pipe-box { padding: 6px 9px; border-radius: var(--r-m); background: var(--panel); box-shadow: inset 0 0 0 1px var(--line); display: flex; flex-direction: column; gap: 5px; }
  .nx-pipe-nodes { display: grid; grid-template-columns: 84px 1fr 88px; align-items: center; gap: 8px; }
  .nx-pnode { padding: 7px 6px; border-radius: var(--r-s); background: var(--glass-in); box-shadow: inset 0 0 0 1px var(--line); display: flex; flex-direction: column; align-items: center; gap: 2px; text-align: center; }
  .nx-pico { width: 24px; height: 24px; border-radius: 8px; display: grid; place-items: center; background: var(--gv); color: var(--on); }
  .nx-pico :global(svg) { width: 14px; height: 14px; }
  .nx-pnode.warn .nx-pico { background: var(--warn); color: var(--on-warn); }
  .nx-pnode.bad .nx-pico { background: var(--bad-f); color: var(--on); }
  .nx-pnode b { font-size: 11px; font-weight: 800; color: var(--ink); line-height: 1.1; }
  .nx-pnode small { font-size: 9.5px; font-weight: 700; color: var(--ink-2); line-height: 1.1; }
  .nx-lanes { display: flex; flex-direction: column; gap: 6px; }
  .nx-lane { display: flex; flex-direction: column; gap: 3px; }
  .nx-llbl { display: flex; justify-content: space-between; font-size: 9.5px; font-weight: 800; color: var(--ink-2); }
  .nx-lbar { position: relative; height: 5px; border-radius: var(--r-pill); background: var(--line); overflow: hidden; }
  .nx-lfill { position: absolute; inset: 0; width: 0; border-radius: var(--r-pill); background: var(--gv); transition: width var(--d-2) var(--e-soft); }
  .nx-lfill.pulse { width: 100%; background: linear-gradient(90deg, transparent, var(--v1), var(--g1), transparent); background-size: 200% 100%; animation: nx-flow 1.4s linear infinite; }
  .nx-lfill.warn { width: 100%; background: var(--warn); animation: none; }
  .nx-lfill.bad { width: 24%; background: var(--bad); animation: none; }
  @keyframes nx-flow { 0% { background-position: 100% 0; } 100% { background-position: -100% 0; } }
  .nx-pmeta { display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; padding-top: 6px; border-top: 1px solid var(--line); }
  .nx-mcell { padding: 4px 6px; border-radius: 9px; background: var(--glass-in); text-align: center; }
  .nx-mcell small { display: block; font-size: 9.5px; font-weight: 700; color: var(--ink-2); }
  .nx-mcell b { display: block; font-size: 11.5px; font-weight: 800; color: var(--ink); font-variant-numeric: tabular-nums; }
  .nx-suite { padding: 6px 9px; border-radius: var(--r-m); background: var(--panel); box-shadow: inset 0 0 0 1px var(--line); display: flex; flex-direction: column; gap: 3px; }
  .nx-shead { display: flex; align-items: center; justify-content: space-between; gap: 6px; margin-bottom: 1px; }
  .nx-shead b { font-size: 11.5px; font-weight: 800; color: var(--ink); }
  .nx-srow { display: flex; align-items: center; justify-content: space-between; gap: 6px; padding: 2px 6px; border-radius: 8px; background: var(--glass-in); font-size: 11px; font-weight: 700; color: var(--ink); }
  .nx-sl { display: flex; align-items: center; gap: 6px; min-width: 0; }
  .nx-stxt { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .nx-sdot { width: 15px; height: 15px; border-radius: 50%; display: grid; place-items: center; font-size: 9px; font-weight: 800; color: var(--on); background: var(--ink-3); flex: none; }
  .nx-sdot.ok { background: var(--ok-f); }
  .nx-sdot.run { background: var(--f1); }
  .nx-sdot.warn { background: var(--warn); color: var(--on-warn); }
  .nx-sdot.bad { background: var(--bad-f); }
  .nx-sms { font-size: 10.5px; font-weight: 800; color: var(--ink-2); font-variant-numeric: tabular-nums; white-space: nowrap; }

  @media (prefers-reduced-motion: reduce) {
    .waves.on i, .cur-float, .qm-bar i, .frm.gen, .link-line.on::after, .nx-lfill.pulse { animation: none; }
  }
</style>
