<script lang="ts">
  import { app } from '../lib/store.svelte';
  import { IS_TABLET, backend, decodeImg, thumbNow } from '../lib/backend';
  import { canCopyHere, installedHere, isClient } from '../lib/clientgames';
  import { clientMode } from '../lib/ipc';
  import { clientSync, copying, copyPct, fmtSpeed, saveSync, saveSyncView } from '../lib/clientsync.svelte';
  import { ICON } from '../lib/icons';
  import { fmtDur, nCapturas, z } from '../lib/format';
  import { DETAIL_SHOTS, canResume } from '../lib/controller.svelte';
  import TopBar from '../components/TopBar.svelte';
  import Hints from '../components/Hints.svelte';
  import Thumb from '../components/Thumb.svelte';
  import AchievementCard from '../components/AchievementCard.svelte';
  import { achState, loadGameAchievements } from '../lib/achievements.svelte';

  const P = $derived(app.platform);
  const T = $derived(P?.titles[app.t]);
  const shots = $derived(T?.shots ?? []);
  const row = $derived(shots.slice(0, DETAIL_SHOTS));
  const coverPath = $derived(T?.cover ?? shots[0]?.path ?? null);

  // Grafismos: se sirven tal cual (sin miniatura). Si fallan al cargar se usa el recurso alternativo.
  const heroUrl = $derived(T?.hero ? (app.artVer, backend.artUrl(T.hero)) : null);
  const logoUrl = $derived(T?.logo ? (app.artVer, backend.artUrl(T.logo)) : null);
  let heroBad = $state('');
  let logoBad = $state('');
  const showHero = $derived(!!heroUrl && heroBad !== heroUrl);
  const showLogo = $derived(!!logoUrl && logoBad !== logoUrl);

  // Sin hero: ampliación borrosa y oscurecida de la portada o de la primera captura.
  let blur = $state('');
  $effect(() => {
    const src = showHero ? null : coverPath;
    if (!src) { blur = ''; return; }
    const known = thumbNow(src);
    if (known) { blur = known; return; }
    const ctl = new AbortController();
    backend.thumb(src, ctl.signal).then((u) => decodeImg(u).then(() => { if (!ctl.signal.aborted) blur = u; }), () => {});
    return () => ctl.abort();
  });

  // Estadísticas
  const secs = $derived(T?.playSeconds ?? 0);
  const hh = $derived(Math.min(999, Math.floor(secs / 3600)));
  const mm = $derived(Math.floor(secs / 60) % 60);
  const hs = $derived(String(hh).padStart(3, '0'));
  const ms = $derived(String(mm).padStart(2, '0'));
  const week = $derived(T?.week?.length === 7 ? T.week : Array(7).fill(0));
  const wmax = $derived(Math.max(...week, 1));
  const wtot = $derived(week.reduce((a, b) => a + b, 0));
  const nSes = $derived(T?.sessions ?? 0);
  // Tiempo de la consola (Switch con cuenta de Nintendo): sus días cuentan como sesiones y llenan la semana.
  const hasConsole = $derived((T?.console?.days?.length ?? 0) > 0);
  // Con partidas registradas (o días de consola), los paneles de horas abren la evolución del juego.
  const hasPlays = $derived((T?.plays?.length ?? 0) > 0 || hasConsole);
  // Sesiones de los últimos 7 días locales (los de las barras): partidas que empiezan en ellos y días de consola.
  const wses = $derived.by(() => {
    if (!T) return 0;
    const d = new Date(app.now); d.setHours(0, 0, 0, 0); d.setDate(d.getDate() - 6);
    const from = d.getTime();
    let n = 0;
    for (const p of T.plays ?? []) if (p[0] >= from) n++;
    for (const [day, min] of T.console?.days ?? []) if (min > 0 && day >= from) n++;
    return n;
  });
  // Menos de una hora va solo en minutos («45 min», no «0 h 45 min»).
  const fmtWeek = (m: number) => (m <= 0 ? 'sin partidas' : m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')} min`);

  // Partida recién cerrada: el contador avanza desde el valor previo y la semana crece.
  // Se detecta antes de pintar para que el contador no repita la animación desde cero.
  let gain = $state<{ id: string; label: string; from: string; addMin: number; week0: number[] | null; wtot0: number } | null>(null);
  $effect.pre(() => {
    const g = app.gain;
    if (!g || !T || g.id !== T.gameId || secs === g.secs) return;
    app.gain = null;
    if (Date.now() - g.at > 30 * 60e3) return;
    const h0 = Math.min(999, Math.floor(g.secs / 3600));
    const m0 = Math.floor(g.secs / 60) % 60;
    const week0 = g.day === new Date().toDateString() && g.week.length === 7 ? g.week : null;
    gain = {
      id: g.id,
      label: `+${fmtDur(g.seconds)}`,
      from: String(h0).padStart(3, '0') + String(m0).padStart(2, '0'),
      addMin: Math.floor((secs - g.secs) / 60),
      week0,
      wtot0: week0 ? week0.reduce((a, b) => a + b, 0) : wtot,
    };
  });
  const gx = $derived(gain && gain.id === T?.gameId ? gain : null);

  // Total semanal contando hacia arriba durante la animación.
  let wshow = $state<number | null>(null);
  $effect(() => {
    if (!gx || gx.wtot0 >= wtot || matchMedia('(prefers-reduced-motion: reduce)').matches) { wshow = null; return; }
    const a = gx.wtot0, b = wtot, t0 = performance.now() + 500;
    let raf = 0;
    const step = (now: number) => {
      const k = Math.min(1, Math.max(0, (now - t0) / 1400));
      wshow = Math.round(a + (b - a) * (1 - (1 - k) ** 3));
      if (k < 1) raf = requestAnimationFrame(step); else wshow = null;
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  });
  // Los días se redondean uno a uno: la suma puede pasar del total (que se trunca), así que se acota.
  const weekText = $derived(fmtWeek(secs > 0 ? Math.min(wshow ?? wtot, Math.floor(secs / 60)) : (wshow ?? wtot)));
  const wmax0 = $derived(gx?.week0 ? Math.max(...gx.week0, 1) : wmax);
  const barH = (v: number, max: number) => (v ? Math.max(6, (v / max) * 40) : 4);

  // Celda del contador: tira de cifras de abajo (inicio) arriba (final). Con ganancia avanza
  // hacia delante desde la cifra previa y da vueltas completas extra si el tiempo ganado la recorre entera.
  const PLACE = [6000, 600, 60, 10, 1]; // minutos que vale cada cifra hhh:mm
  function strip(d: number, i: number) {
    if (!gx) return { n: d, digits: Array.from({ length: d + 1 }, (_, k) => d - k), up: false };
    const a = +gx.from[i];
    const n = ((d - a + 10) % 10) + 10 * Math.min(2, Math.floor(gx.addMin / (PLACE[i] * 10)));
    return { n, digits: Array.from({ length: n + 1 }, (_, k) => (((d - k) % 10) + 10) % 10), up: n > 0 };
  }

  // Botón Jugar / Jugando (M4) + píldora de partida en PC cliente (R1)
  const playing = $derived(!!T?.gameId && app.playing?.id === T.gameId);
  const here = $derived.by(() => { void clientSync.localVer; return installedHere(T); });
  const copyable = $derived(!IS_TABLET && canCopyHere(T));
  const copyingThis = $derived(!!T?.id && copying.id === T.id);
  const syncView = $derived(saveSyncView(T?.id, saveSync.nowMs));
  const clientPartidaEligible = $derived(isClient() && !IS_TABLET && !!T?.id && !T?.members && (here || copyable || copyingThis));
  const showPartida = $derived(!!T?.launchable && !playing && clientPartidaEligible);
  const via = $derived.by(() => {
    if (isClient()) {
      if (showPartida) return here ? 'En este PC' : 'Streaming';
      return here ? 'En este equipo' : `Streaming · ${clientMode?.hostName ?? 'PC principal'}`;
    }
    return T?.source === 'manual' ? 'Ejecutable propio' : `Con ${T?.launcher ?? 'lanzador'}`;
  });
  let tick = $state(Date.now());
  $effect(() => {
    if (!playing) return;
    let id: ReturnType<typeof setInterval> | undefined;
    const start = () => {
      if (id !== undefined) return;
      tick = Date.now();
      id = setInterval(() => {
        if (!document.hidden) tick = Date.now();
      }, 1000);
    };
    const stop = () => {
      if (id !== undefined) {
        clearInterval(id);
        id = undefined;
      }
    };
    const onVis = () => (document.hidden ? stop() : start());
    if (!document.hidden) start();
    document.addEventListener('visibilitychange', onVis);
    return () => {
      stop();
      document.removeEventListener('visibilitychange', onVis);
    };
  });
  const sess = $derived.by(() => {
    const s = Math.max(0, Math.floor((tick - (app.playing?.since ?? tick)) / 1000));
    return `${z(Math.floor(s / 3600))}:${z(Math.floor(s / 60) % 60)}:${z(s % 60)}`;
  });

  const compactAgo = (s: string) => {
    const t = s.trim();
    if (!t) return 'Al día';
    if (t === 'ahora mismo') return 'ahora';
    return t.replace(/^hace\s+/i, '').replace(/^el\s+/i, '');
  };

  const partSyncing = $derived(here && saveSync.busy && saveSync.id === T?.id);
  const partConflict = $derived(here && (syncView.conflict || saveSync.confirmId === T?.id));
  const partKey = $derived(here ? 'dsync' : 'dcopy');
  const partTone = $derived<'ok' | 'warn' | 'bad' | 'dl'>(
    !here ? 'dl' : partConflict ? 'bad' : syncView.pending ? 'warn' : partSyncing ? 'dl' : 'ok',
  );
  const partLiqPct = $derived(!here && copyingThis ? copyPct() : 0);
  const partTooltip = $derived.by(() => {
    if (!here) {
      if (copyingThis) {
        const sp = fmtSpeed(copying.speedBps);
        return sp ? `Copiando ${copyPct()} % · ${sp}` : `Copiando ${copyPct()} %`;
      }
      return 'Descargar el juego a este equipo para jugarlo en local';
    }
    return syncView.detail;
  });

  // Transiciones animadas entre estados (M4 + R1)
  let playSweep = $state(false);
  let playSquash = $state(false);
  let titleRoll = $state(false);
  let subRoll = $state(false);
  let partFlash = $state(false);
  let partPop = $state(false);
  let partShake = $state(false);
  let justSynced = $state(false);
  let iconMorph = $state(false);
  let lblRoll = $state(false);

  const partIcon = $derived<'dl' | 'sync' | 'warn' | 'chk'>(
    !here ? 'dl' : partConflict ? 'warn' : justSynced ? 'chk' : 'sync',
  );
  const partLabel = $derived.by(() => {
    if (!here) return copyingThis ? `${copyPct()} %` : 'Bajar';
    if (partSyncing) return 'Sincr…';
    if (partConflict) return 'Conflicto';
    if (justSynced) return 'Al día';
    if (syncView.pending) return syncView.elapsed || 'Subir';
    return compactAgo(syncView.shortLabel);
  });
  const playTitleTxt = $derived(playing ? (canResume(T?.gameId) ? 'Volver a la partida' : 'Jugando') : 'Jugar');
  const playSubKind = $derived(playing ? 'session' : via);

  // Misma clave que usan el modal de logros y Y (gameId ?? dir); el efecto depende solo de ese texto, no del objeto del juego.
  const achKey = $derived(T ? (T.gameId ?? T.dir) : '');

  let prevGid = '';
  let prevPlaying = false;
  let prevShowPartida = false;
  let prevTitleTxt = '';
  let prevSubKind = '';
  let prevTone = '';
  let prevSyncing = false;
  let prevCopying = false;
  let prevHere = false;
  let prevIcon = '';
  let prevLbl = '';
  const timers = new Map<string, ReturnType<typeof setTimeout>>();

  function pulseFlag(key: string, set: (v: boolean) => void, ms: number) {
    const prev = timers.get(key);
    if (prev) clearTimeout(prev);
    set(false);
    const id = setTimeout(() => {
      set(true);
      timers.set(key, setTimeout(() => { set(false); timers.delete(key); }, ms));
    }, 0);
    timers.set(key, id);
  }

  function triggerPlayPulse() {
    pulseFlag('sweep', (v) => (playSweep = v), 650);
    pulseFlag('squash', (v) => (playSquash = v), 500);
  }

  $effect(() => {
    const gid = achKey;
    const isPlaying = playing;
    const sp = showPartida;
    const tTxt = playTitleTxt;
    const sKind = playSubKind;
    const tone = partTone;
    const syncing = partSyncing;
    const cop = copyingThis;
    const loc = here;
    const ico = partIcon;
    const lbl = partLabel;

    if (gid !== prevGid) {
      prevGid = gid;
      prevPlaying = isPlaying;
      prevShowPartida = sp;
      prevTitleTxt = tTxt;
      prevSubKind = sKind;
      prevTone = tone;
      prevSyncing = syncing;
      prevCopying = cop;
      prevHere = loc;
      prevIcon = ico;
      prevLbl = lbl;
      justSynced = false;
      return;
    }

    if (isPlaying !== prevPlaying || sp !== prevShowPartida) {
      triggerPlayPulse();
    }
    if (tTxt !== prevTitleTxt) pulseFlag('troll', (v) => (titleRoll = v), 380);
    if (sKind !== prevSubKind) pulseFlag('sroll', (v) => (subRoll = v), 380);

    const finishedSync = prevSyncing && !syncing && tone === 'ok';
    const finishedCopy = prevCopying && !cop && loc && !prevHere;
    if (finishedSync || finishedCopy) {
      justSynced = true;
      pulseFlag('pflash', (v) => (partFlash = v), 580);
      pulseFlag('ppop', (v) => (partPop = v), 440);
      if (finishedCopy) triggerPlayPulse();
      const prevChk = timers.get('chk');
      if (prevChk) clearTimeout(prevChk);
      timers.set('chk', setTimeout(() => { justSynced = false; timers.delete('chk'); }, 1500));
    } else if (tone !== prevTone) {
      if (tone === 'bad') pulseFlag('pshake', (v) => (partShake = v), 460);
      else if (tone === 'warn' || tone === 'dl') pulseFlag('ppop', (v) => (partPop = v), 440);
    }

    if (ico !== prevIcon) pulseFlag('imorph', (v) => (iconMorph = v), 380);
    if (lbl !== prevLbl && !(cop && prevCopying)) pulseFlag('lroll', (v) => (lblRoll = v), 380);

    if (!sp && (app.focus === 'dsync' || app.focus === 'dcopy') && T?.launchable) {
      app.focus = 'play';
    }

    prevPlaying = isPlaying;
    prevShowPartida = sp;
    prevTitleTxt = tTxt;
    prevSubKind = sKind;
    prevTone = tone;
    prevSyncing = syncing;
    prevCopying = cop;
    prevHere = loc;
    prevIcon = ico;
    prevLbl = lbl;
  });

  $effect(() => () => {
    for (const id of timers.values()) clearTimeout(id);
    timers.clear();
  });

  const longName = $derived((T?.name.length ?? 0) > 22);
  const focusShots = $derived(!IS_TABLET && (app.focus.startsWith('ds') || app.focus === 'dall'));
  $effect(() => {
    const gid = achKey;
    if (gid) void loadGameAchievements(gid);
  });
</script>

{#if T}
  <TopBar crumbs={['Inicio', P?.name ?? '', T.name]} />

  <div class="glass banner static" class:par={focusShots}>
    <div class="face">
      {#if showHero}
        <img class="hero" alt="" src={heroUrl} draggable="false" onerror={() => (heroBad = heroUrl ?? '')} />
      {:else}
        <div class="hfb" class:plain={!blur} style={blur ? `background-image:url(${blur})` : ''}></div>
      {/if}
      <div class="bshade"></div>
    </div>
  </div>
  {#if showLogo}
    <div class="dlogo-halo" class:par={focusShots} aria-hidden="true"></div>
    <img class="dlogo" class:par={focusShots} alt={T.name} src={logoUrl} draggable="false" onerror={() => (logoBad = logoUrl ?? '')} />
  {:else}
    <div class="dlogo txt" class:sm={longName} class:par={focusShots}>{T.name}</div>
  {/if}

  <AchievementCard
    gameId={achKey}
    title={T.name}
    coverPath={coverPath}
    summary={achState.summary}
    focused={app.focus === 'dach'}
  />

  {#if T.launchable}
    <div class="play-slot" class:split={showPartida}>
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div
        class="glass play fx"
        class:f={app.focus === 'play'}
        class:on={playing}
        class:long={playing && canResume(T?.gameId)}
        class:sweep={playSweep}
        class:squash={playSquash}
        data-k="play"
        data-act="play"
        onclick={triggerPlayPulse}
      >
        <div class="face">
          <span class="m4-aur" aria-hidden="true"></span>
          <span class="m4-prism" aria-hidden="true"></span>
          <span class="m4-play-glow" aria-hidden="true"></span>
          <span class="pi">{@html ICON.play}</span>
          <span class="m4-txt">
            <span class="m4-tw"><b class:txt-roll={titleRoll}>{playTitleTxt}</b></span>
            <span class="m4-tw"><small class:txt-roll={subRoll}><i class="live-dot" aria-hidden="true"></i><span>{playing ? `Sesión ${sess}` : via}</span></small></span>
          </span>
        </div>
      </div>

      {#if isClient() && !IS_TABLET && T.id && !T.members}
        <div class="r1-wrap" aria-hidden={!showPartida}>
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <div
            class="glass r1-side st-{partTone}"
            class:fx={showPartida}
            class:f={showPartida && app.focus === partKey}
            class:syncing={partSyncing}
            class:flash={partFlash}
            class:pop={partPop}
            class:shake={partShake}
            data-k={partKey}
            data-act={partKey}
            role="button"
            tabindex="-1"
            title={partTooltip}
          >
            <div class="face">
              <span class="r1-bg bg-ok" aria-hidden="true"></span>
              <span class="r1-bg bg-warn" aria-hidden="true"></span>
              <span class="r1-bg bg-bad" aria-hidden="true"></span>
              <span class="r1-bg bg-dl" aria-hidden="true"></span>
              <div class="r1-liq" style="height:{partLiqPct}%" aria-hidden="true">
                <svg viewBox="0 0 200 10" preserveAspectRatio="none"><path d="M0 5 Q25 0 50 5 T100 5 T150 5 T200 5 V10 H0 Z" /></svg>
              </div>
              <span class="r1-flash" aria-hidden="true"></span>
              <span class="r1-disc">
                <span class="r1-ic" class:morph={iconMorph}>
                  {#if partIcon === 'dl'}
                    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3v12m0 0-4-4m4 4 4-4M4 19h16" /></svg>
                  {:else if partIcon === 'warn'}
                    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 9v4m0 4h.01M10.3 3.8 2.4 18a2 2 0 0 0 1.7 3h15.8a2 2 0 0 0 1.7-3L13.7 3.8a2 2 0 0 0-3.4 0z" /></svg>
                  {:else if partIcon === 'chk'}
                    <svg viewBox="0 0 24 24" aria-hidden="true"><path class="chk-path" d="M4.5 12.5 L9.5 17.5 L19.5 6.5" /></svg>
                  {:else}
                    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M21 12a9 9 0 0 1-15 6.7L3 16" /><path d="M3 12a9 9 0 0 1 15-6.7L21 8" /><path d="M21 3v5h-5M3 21v-5h5" /></svg>
                  {/if}
                </span>
              </span>
              <span class="r1-lbl" class:txt-roll={lblRoll}>{partLabel}</span>
            </div>
          </div>
        </div>
      {/if}
    </div>
  {:else}
    <div class="nolaunch pill"><b>Sin lanzador</b><small>Start → Datos → Lanzamiento</small></div>
  {/if}

  <div class="dpanel dhours pill" class:fx={hasPlays} class:f={app.focus === 'dhrs'} data-k="dhrs" data-act="evo">
    <div class="hsub">Horas jugadas{nSes > 0 ? ` · ${nSes} ${nSes === 1 ? 'sesión' : 'sesiones'}` : ''}</div>
    {#snippet cell(d: number, i: number)}
      {@const st = strip(d, i)}
      <span class="c" class:up={st.up} style="--gd:{(gx ? 500 + (4 - i) * 110 : i * 90) + 1500}ms"><b style="--n:{-st.n};animation-delay:{gx ? 500 + (4 - i) * 110 : i * 90}ms">{#each st.digits as v}<span>{v}</span>{/each}</b></span>
    {/snippet}
    {#if gx}{#key gx}<span class="gainchip">{gx.label}</span>{/key}{/if}
    {#key `${T.gameId ?? T.dir}|${hs}|${ms}`}
      <div class="odo" class:gain={!!gx}>
        {#each [...hs] as d, i}{@render cell(+d, i)}{/each}<span class="u">h</span>
        {#each [...ms] as d, i}{@render cell(+d, i + 3)}{/each}<span class="u">min</span>
      </div>
    {/key}
  </div>

  {#if T.launchable || hasConsole}
    <div class="dpanel dweek pill" class:fx={hasPlays} class:f={app.focus === 'dwk'} data-k="dwk" data-act="evo">
      <div class="chart">
        {#if gx}{#key gx}<span class="gainchip wk">{gx.label}</span>{/key}{/if}
        <div class="hsub" style="margin:0">Últimos 7 días · <span class:wcount={wshow !== null}>{weekText}</span>{wses > 0 ? ` · ${wses} ${wses === 1 ? 'sesión' : 'sesiones'}` : ''}</div>
        {#key gx}
          <div class="weekbars" class:gain={!!gx}>
            {#each week as v, i}
              {@const v0 = Math.min(v, gx?.week0?.[i] ?? v)}
              <i class:z={!v} class:today={i === 6} style="height:{barH(v, wmax)}px;--h0:{barH(v0, wmax0)}px;--dl:{i * 70}ms">{#if v > v0}<em style="height:{((v - v0) / v) * 100}%"></em>{/if}</i>
            {/each}
          </div>
        {/key}
      </div>
    </div>
  {/if}

  <div class="dsect">Capturas<span>{shots.length}</span></div>
  {#each row as s, i (s.path)}
    <div class="glass dshot fx" class:f={app.focus === 'ds' + i} data-k="ds{i}" data-act="dshot:{i}" data-hero="shot:{s.path}" style="left:{64 + i * 192}px">
      <div class="face"><Thumb path={s.path} /></div>
    </div>
  {/each}
  {#if shots.length}
    <div class="glass dall fx" class:f={app.focus === 'dall'} data-k="dall" data-act="dall" data-hero="shots-all:{achKey}" style="left:{64 + row.length * 192}px;width:{Math.round(176 * 0.8)}px">
      <div class="face"><div>Ver todas<span>{nCapturas(shots.length)}</span></div></div>
    </div>
  {:else}
    <div class="dnone">Todavía no hay capturas de este juego</div>
  {/if}

  <Hints list={[
    ['A', app.focus === 'play' ? (playing ? (canResume(T?.gameId) ? 'Volver' : 'En marcha') : 'Jugar') : app.focus === 'dach' ? 'Ver logros' : app.focus === 'dcopy' ? (copyingThis ? 'Ver descarga' : 'Descargar') : app.focus === 'dsync' ? (partConflict ? 'Resolver conflicto' : 'Sincronizar partida') : app.focus === 'dhrs' || app.focus === 'dwk' ? 'Estadísticas' : /^ds\d/.test(app.focus) ? 'Ver' : 'Seleccionar', 'a'],
    ...(T.launchable && !playing && app.focus !== 'play' ? [['X', 'Jugar', 'x'] as [string, string, string]] : []),
    ...(showPartida ? [['Y', copyingThis ? 'Descarga' : !here ? 'Descargar' : partConflict ? 'Resolver' : 'Sincronizar', 'y'] as [string, string, string]] : []),
    ['Start', 'Ajustes', 'menu'],
    ['B', 'Volver', 'b'],
  ]} />
{/if}
