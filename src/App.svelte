<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import type { TransitionConfig } from 'svelte/transition';
  import { app } from './lib/store.svelte';
  import { learnKeydown } from './lib/learn.svelte';
  import { boot, onKeyDown, onScreenClick, onScreenDblClick, onScreenMove, startGamepad, startMouse, hideToast, cmd, intro, calm } from './lib/controller.svelte';
  import { buildBackground } from './lib/bg';
  import { bl, rbGrad, variablesCSS } from './lib/atmos';
  import { lchToRgb } from './lib/oklch';
  import { syncLightbarAtmos } from './lib/nexus.svelte';
  import { ICON, RAINBOW } from './lib/icons';
  import BgBlobs from './components/BgBlobs.svelte';
  import NieveNavidad from './components/racha/NieveNavidad.svelte';
  import { isHoliday, localDay } from './lib/readgoals';
  import { parallaxFor } from './lib/juice';
  import { LEAVE_MS, cancelAnims, fadeOut, hold, leave, menuIn, menuOut, motionOn } from './lib/motion';
  import { IS_TABLET } from './lib/backend';
  import { lastSyncLabel, remoteStatus } from './lib/remote/status.svelte';
  const RBY = rbGrad('180deg');
  // Tramo de arcoíris de la sección actual (subrayado de pestañas); dentro de un juego, su degradado.
  const rbsec = $derived.by(() => {
    if (app.secSlot === null) return 'var(--grad)';
    const d = 1 / 6;
    const t = app.secSlot / 6;
    const a = Math.max(0, Math.min(t - d / 2, 1 - d));
    return rbGrad('90deg', a, a + d);
  });
  import Home from './screens/Home.svelte';
  import Titles from './screens/Titles.svelte';
  import Detail from './screens/Detail.svelte';
  import Shots from './screens/Shots.svelte';
  import Viewer from './screens/Viewer.svelte';
  import Stats from './screens/Stats.svelte';
  import Evo from './screens/Evo.svelte';
  import Streak from './screens/Streak.svelte';
  import GameStats from './screens/GameStats.svelte';
  import AchievementsHub from './screens/AchievementsHub.svelte';
  import Releases from './screens/Releases.svelte';
  import Wishlist from './screens/Wishlist.svelte';
  import Settings from './screens/Settings.svelte';
  import ActionMenu from './screens/ActionMenu.svelte';
  import GameSettings from './screens/GameSettings.svelte';
  import GameForm from './screens/GameForm.svelte';
  import AddChooser from './screens/AddChooser.svelte';
  import GameDirWizard from './screens/GameDirWizard.svelte';
  import HiddenList from './screens/HiddenList.svelte';
  import NintendoImport from './screens/NintendoImport.svelte';
  import MoveTo from './screens/MoveTo.svelte';
  import AccentPicker from './screens/AccentPicker.svelte';
  import CollForm from './screens/CollForm.svelte';
  import GamePicker from './screens/GamePicker.svelte';
  import AddColl from './screens/AddColl.svelte';
  import SgdbTitles from './screens/SgdbTitles.svelte';
  import SgdbPicker from './screens/SgdbPicker.svelte';
  import Phrases from './screens/Phrases.svelte';
  import Saves from './screens/Saves.svelte';
  import Library from './screens/Library.svelte';
  import StatusBar from './screens/StatusBar.svelte';
  import ReleasePicker from './screens/ReleasePicker.svelte';
  import AchievementsModal from './screens/AchievementsModal.svelte';
  import Search from './screens/Search.svelte';
  import Osk from './components/Osk.svelte';
  import PairRequest from './components/PairRequest.svelte';
  import UseOtherPc from './components/UseOtherPc.svelte';
  import AudioMenu from './components/AudioMenu.svelte';
  import ResumePill from './components/ResumePill.svelte';
  import CopyModal from './components/CopyModal.svelte';
  import SaveConflictModal from './components/SaveConflictModal.svelte';
  import { copying, copyPct, fmtSpeed, openCopyModal } from './lib/clientsync.svelte';

  let w = $state(1280);
  let h = $state(720);
  // El escenario es siempre 1280x720 y se escala para caber (letterbox): igual en cualquier pantalla.
  // Escala en múltiplos de 1/16 de píxel de dispositivo: 1280·k/16 y 720·k/16 son enteros, así el
  // escenario cae exacto en píxeles físicos (evita bordes redondeados cortados y texto desplazado en 4K).
  const dpr = $derived.by(() => { void w; void h; return window.devicePixelRatio || 1; });
  // En la tablet (16:10) el escenario mide 1280x800 para llenar la pantalla sin franjas.
  const SH = IS_TABLET ? 800 : 720;
  const sc = $derived(Math.max(0.1, Math.floor(Math.min(w / 1280, h / SH) * dpr * 16)) / 16 / dpr);
  const ox = $derived(Math.round(((w - 1280 * sc) / 2) * dpr) / dpr);
  const oy = $derived(Math.round(((h - SH * sc) / 2) * dpr) / dpr);
  // En la tele 4K a 300 % (1280×720 CSS) la escala es 1:1 y sin desplazamiento: omitir `transform` evita forzar
  // una capa raíz compuesta de 3840×2160 píxeles físicos en WebView2.
  const stageTransform = $derived(ox === 0 && oy === 0 && sc === 1 ? '' : `transform:translate(${ox}px,${oy}px) scale(${sc});`);
  const bg = buildBackground();
  const isChristmas = $derived(isHoliday(localDay(app.now.getTime())));
  let error = $state('');

  let atmosKey = -1;

  // Atmósfera de interfaz (tokens --acc/--f1/etc.) y manchas de fondo en un único <canvas> (BgBlobs):
  // evita 18 capas DOM animadas + doble búfer dentro de scale(4) que disparaban el límite de capas GPU en 4K.
  let atmosCss = $state('');
  let ghostCss = $state('');
  let blobH1 = $state(200);
  let blobH2 = $state(225);
  let blobDur = $state(700);
  let lastBgKey = '';
  function applyUiAtmos(h1: number, h2: number) {
    const vars = variablesCSS(h1, h2);
    atmosCss = Object.entries(vars)
      .filter(([k]) => k !== '--b1' && k !== '--b2' && k !== '--b3')
      .map(([k, v]) => `${k}:${v}`)
      .join(';');
    const isHome = app.view === 'home' || app.view === 'stats' || app.view === 'releases' || app.view === 'wishlist' || app.overlay === 'settings';
    const [r, g, b] = lchToRgb(0.68, 0.19, ((h1 % 360) + 360) % 360);
    syncLightbarAtmos(isHome ? 'home' : 'app', [r, g, b]);
  }
  function ghostVars(h1: number, h2: number) {
    return `--bg1:${bl(h1)};--bg2:${bl(h2)}`;
  }

  $effect(() => {
    const target = app.atmosTarget;
    applyUiAtmos(target.h1, target.h2);
    const key = untrack(() => app.animKey);
    const jump = key !== atmosKey;
    atmosKey = key;
    const bgKey = `${target.h1.toFixed(1)},${target.h2.toFixed(1)}`;
    if (!lastBgKey) {
      lastBgKey = bgKey;
      ghostCss = ghostVars(target.h1, target.h2);
      blobDur = 0;
      blobH1 = target.h1;
      blobH2 = target.h2;
      return;
    }
    if (jump) ghostCss = ghostVars(target.h1, target.h2);
    if (bgKey === lastBgKey) return;
    lastBgKey = bgKey;
    const reduced = typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    const behindOverlay = untrack(() => !!(app.overlay || app.audioMenu || app.osk.open));
    blobDur = reduced || IS_TABLET || behindOverlay ? 0 : (jump ? 240 : 700);
    blobH1 = target.h1;
    blobH2 = target.h2;
  });
  // Va después del efecto anterior: un cambio de pantalla sin cambio de color no cuenta para el siguiente.
  $effect(() => { atmosKey = app.animKey; });

  // Hints de los paneles (fuera de #screen y del teclado en pantalla, que ya atienden los suyos).
  function onStageClick(e: MouseEvent) {
    const t = e.target as HTMLElement;
    if (t.closest('#screen, .oskscrim')) return;
    const act = t.closest<HTMLElement>('[data-hact]')?.dataset.hact;
    if (act) cmd(act);
  }

  onMount(() => {
    if (IS_TABLET) document.documentElement.classList.add('tablet');
    boot().catch((e) => { console.error(e); error = String(e); });
    startGamepad();
    startMouse();
    let t: ReturnType<typeof setTimeout>;
    const show = () => {
      document.body.classList.remove('nocursor');
      clearTimeout(t);
      t = setTimeout(() => document.body.classList.add('nocursor'), 4000);
    };
    window.addEventListener('mousemove', show);
    show();
    // Los elementos clicables son divs: se marcan como botones para los lectores de pantalla.
    const stage = document.getElementById('stage');
    const init = app.atmosTarget;
    applyUiAtmos(init.h1, init.h2);
    ghostCss = ghostVars(init.h1, init.h2);
    blobDur = 0;
    blobH1 = init.h1;
    blobH2 = init.h2;
    lastBgKey = `${init.h1.toFixed(1)},${init.h2.toFixed(1)}`;
    const tagNode = (el: HTMLElement) => {
      if (!el.hasAttribute('role')) el.setAttribute('role', 'button');
    };
    const tagTree = (root: ParentNode) => {
      root.querySelectorAll<HTMLElement>('[data-act],[data-set],[data-item],.scat').forEach(tagNode);
    };
    const mo = new MutationObserver((mutations) => {
      for (const m of mutations) {
        for (let i = 0; i < m.addedNodes.length; i++) {
          const n = m.addedNodes[i];
          if (n instanceof HTMLElement) {
            if (n.matches('[data-act],[data-set],[data-item],.scat')) tagNode(n);
            tagTree(n);
          }
        }
      }
    });
    if (stage) mo.observe(stage, { childList: true, subtree: true });
    if (stage) tagTree(stage);
    return () => { window.removeEventListener('mousemove', show); clearTimeout(t); mo.disconnect(); };
  });
  // La pantalla que se va se queda debajo de la nueva: entera los primeros ~90 ms (la nueva ya la cubre al aparecer)
  // y luego se funde. Pierde el id #screen al instante, para que todo lo que busca la pantalla encuentre la nueva.
  // Sin animación de pantalla (transición compartida, arranque) o en la tablet se quita sin más.
  function screenOut(node: Element): TransitionConfig {
    node.removeAttribute('id');
    node.classList.add('leaving');
    if (!app.anim || IS_TABLET || calm()) return { duration: 0 };
    // Acercar: cada pieza se va por su cuenta (sin fundir contenedores con cristal) y la pantalla se quita al acabar.
    if (motionOn()) { leave(node as HTMLElement, app.anim); return { duration: LEAVE_MS }; }
    return { duration: 220, css: (t) => `opacity:${Math.min(1, t / 0.6).toFixed(3)}` };
  }
  // Los modales (.modal) y Ajustes nacen en abanico con onda de color desde lo enfocado; los laterales siguen con CSS.
  function modalIn(node: HTMLElement) {
    if (!motionOn()) return;
    menuIn(node);
    hold(580);
  }
  function modalOut(node: Element): TransitionConfig {
    if (calm()) return { duration: 0 };
    const panel = node.querySelector<HTMLElement>('.modal');
    if (motionOn()) {
      const ms = 220;
      if (panel) menuOut(panel, ms);
      fadeOut(node as HTMLElement, ms, panel);
      hold(260);
      return { duration: ms, css: () => 'pointer-events:none' };
    }
    return { duration: 130, easing: (t) => 1 - (1 - t) ** 2, css: (t) => `opacity:${t};pointer-events:none` };
  }

  let finishShow = $state(false);
  let finishTimer: ReturnType<typeof setTimeout> | undefined;
  const FINISH_CF = Array.from({ length: 18 }, (_, i) => {
    const ang = (Math.PI * 2 * i) / 18;
    const dist = 48 + (i % 4) * 26;
    return {
      dx: Math.round(Math.cos(ang) * dist),
      dy: Math.round(Math.sin(ang) * dist + 34),
      dr: (i * 67) % 360,
      col: RAINBOW[i % RAINBOW.length].c,
    };
  });
  $effect(() => {
    const n = app.finishBurst.n;
    if (!n || IS_TABLET || calm()) return;
    finishShow = true;
    clearTimeout(finishTimer);
    finishTimer = setTimeout(() => { finishShow = false; }, 1650);
    return () => clearTimeout(finishTimer);
  });

  let bgPar = $state({ gx: 0, gy: 0, bx: 0, by: 0 });
  $effect(() => {
    void app.focus;
    void app.goff;
    void app.p;
    void app.t;
    void app.s;
    void app.view;
    void app.titlesTab;
    if (IS_TABLET || calm() || app.view === 'viewer') {
      bgPar = { gx: 0, gy: 0, bx: 0, by: 0 };
      return;
    }
    if (app.overlay || app.audioMenu || app.osk.open) return;
    const scrollY = app.goff;
    const raf = requestAnimationFrame(() => {
      const stage = document.getElementById('stage');
      const f = document.querySelector<HTMLElement>('#screen .fx.f');
      let nx = 0.5, ny = 0.5;
      if (stage && f) {
        const sb = stage.getBoundingClientRect();
        const fb = f.getBoundingClientRect();
        if (sb.width && sb.height) {
          nx = ((fb.left + fb.right) / 2 - sb.left) / sb.width;
          ny = ((fb.top + fb.bottom) / 2 - sb.top) / sb.height;
        }
      }
      bgPar = parallaxFor(nx, ny, scrollY);
    });
    return () => cancelAnimationFrame(raf);
  });
</script>

<svelte:window bind:innerWidth={w} bind:innerHeight={h} onkeydown={onKeyDown} onkeyup={learnKeydown} />

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div id="stage" onclick={onStageClick} data-theme={app.config.theme === 'dark' ? 'dark' : 'light'} data-motion={IS_TABLET ? undefined : app.config.motionStyle} style="{stageTransform}{atmosCss};--rby:{RBY};--rbsec:{rbsec};--acc:var(--f1);--accv:var(--v1);--acc-ink:var(--on)">
  <div class="bg" style={ghostCss}>
    <BgBlobs h1={blobH1} h2={blobH2} dur={blobDur} dark={app.config.theme === 'dark'} paused={!!(app.overlay || app.audioMenu || app.osk.open)} />
    <div class="bg-layer bg-ghosts" style="transform:translate3d({bgPar.gx}px,{bgPar.gy}px,0)">{@html bg.ghosts}</div>
    <div class="bg-layer bg-bokeh" style="transform:translate3d({bgPar.bx}px,{bgPar.by}px,0)">{@html bg.bokeh}</div>
  </div>
  <div id="fx-back" aria-hidden="true"></div>
  {#if isChristmas && app.view !== 'viewer'}
    <NieveNavidad plane="back" dark={app.config.theme === 'dark'} paused={!!(app.overlay || app.audioMenu || app.osk.open)} height={SH} />
  {/if}
  {#if app.ready}
    {#key app.animKey}
      <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
      <div id="screen" class="screen {app.anim}" style="--to:{app.transOrigin}" use:intro out:screenOut onmousemove={onScreenMove} onclick={onScreenClick} ondblclick={onScreenDblClick}>
        {#if app.view === 'home'}<Home />
        {:else if app.view === 'titles'}<Titles />
        {:else if app.view === 'detail'}<Detail />
        {:else if app.view === 'shots'}<Shots />
        {:else if app.view === 'stats'}<Stats />
        {:else if app.view === 'evo'}<Evo />
        {:else if app.view === 'gstats'}<GameStats />
        {:else if app.view === 'streak'}<Streak />
        {:else if app.view === 'achievements'}<AchievementsHub />
        {:else if app.view === 'releases'}<Releases />
        {:else if app.view === 'wishlist'}<Wishlist />
        {:else}<Viewer />{/if}
      </div>
    {/key}
    {#if app.overlay}
      {#key app.overlay}
        <div class="ov-host" use:modalIn out:modalOut onintrostart={(e) => { e.currentTarget.classList.remove('closing'); cancelAnims(e.currentTarget); }} onoutrostart={(e) => e.currentTarget.classList.add('closing')}>
          {#if app.overlay === 'settings'}<Settings />
          {:else if app.overlay === 'form'}<GameForm />
          {:else if app.overlay === 'menu'}<ActionMenu />
          {:else if app.overlay === 'gameset'}<GameSettings />
          {:else if app.overlay === 'add'}<AddChooser />
          {:else if app.overlay === 'gdir'}<GameDirWizard />
          {:else if app.overlay === 'hidden'}<HiddenList />
          {:else if app.overlay === 'ntimport'}<NintendoImport />
          {:else if app.overlay === 'moveto'}<MoveTo />
          {:else if app.overlay === 'accent'}<AccentPicker />
          {:else if app.overlay === 'collform'}<CollForm />
          {:else if app.overlay === 'picker'}<GamePicker />
          {:else if app.overlay === 'addcoll'}<AddColl />
          {:else if app.overlay === 'sgdbtitles'}<SgdbTitles />
          {:else if app.overlay === 'sgdb'}<SgdbPicker />
          {:else if app.overlay === 'phrases'}<Phrases />
          {:else if app.overlay === 'saves'}<Saves />
          {:else if app.overlay === 'library'}<Library />
          {:else if app.overlay === 'status'}<StatusBar />
          {:else if app.overlay === 'release'}<ReleasePicker />
          {:else if app.overlay === 'achievements'}<AchievementsModal />
          {:else if app.overlay === 'search'}<Search />
          {:else if app.overlay === 'copy'}<CopyModal />{/if}
        </div>
      {/key}
    {/if}
    {#if app.audioMenu}
      <div class="ov-host ov-top" use:modalIn out:modalOut onintrostart={(e) => { e.currentTarget.classList.remove('closing'); cancelAnims(e.currentTarget); }} onoutrostart={(e) => e.currentTarget.classList.add('closing')}><AudioMenu /></div>
    {/if}
    {#if app.osk.open}
      <div class="ov-host ov-top" use:modalIn out:modalOut onintrostart={(e) => { e.currentTarget.classList.remove('closing'); cancelAnims(e.currentTarget); }} onoutrostart={(e) => e.currentTarget.classList.add('closing')}><Osk /></div>
    {/if}
  {/if}
  {#if error}<div class="note pill" style="left:50%;top:330px">No se pudo iniciar: {error}</div>{/if}
  {#if IS_TABLET}<ResumePill />{/if}
  {#if !IS_TABLET}<PairRequest /><UseOtherPc /><SaveConflictModal />{/if}
  {#if !IS_TABLET && copying.id && app.overlay !== 'copy'}
    <button
      type="button"
      class="cpfloat"
      title="Ver progreso de descarga"
      onclick={() => openCopyModal(copying.id, copying.name)}
    >
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12m0 0l-4-4m4 4l4-4M4 19h16" /></svg>
      <span class="cpfname">{copying.name}</span>
      <b>{copyPct()} %</b>
      {#if fmtSpeed(copying.speedBps)}<small>{fmtSpeed(copying.speedBps)}</small>{/if}
      <i class="cpfbar" style="width:{copyPct()}%"></i>
    </button>
  {/if}
  {#if IS_TABLET && !remoteStatus.online}
    <!-- Tablet: el PC no responde; arriba a la derecha para no tapar pestañas ni migas. -->
    <div class="offpill" role="status" style="position:absolute;right:24px;top:4px;height:22px;display:inline-flex;align-items:center;padding:0 12px;border-radius:var(--r-pill);background:rgba(40,46,58,.84);-webkit-backdrop-filter:blur(12px);backdrop-filter:blur(12px);box-shadow:inset 0 1px 0 rgba(255,255,255,.25),0 6px 16px -8px rgba(0,0,0,.5);color:var(--on);font-size:var(--t-xs);font-weight:700;z-index:49;pointer-events:none;white-space:nowrap">Sin conexión{lastSyncLabel() ? ` · datos de ${lastSyncLabel()}` : ''}{remoteStatus.pending ? ` · ${remoteStatus.pending} cambio${remoteStatus.pending === 1 ? '' : 's'} por enviar` : ''}</div>
  {/if}
  {#if finishShow}
    {#key app.finishBurst.n}
      <div class="finish-burst" aria-hidden="true">
        <div class="fb-stamp">
          <span class="fb-ic">{@html ICON.check}</span>
          <span>Terminado</span>
        </div>
        {#each FINISH_CF as p}
          <i class="fb-cf" style="background:{p.col};--dx:{p.dx}px;--dy:{p.dy}px;--dr:{p.dr}deg"></i>
        {/each}
      </div>
    {/key}
  {/if}
  <div id="toast" class:on={app.toastOn} onclick={hideToast} role="presentation">{app.toastMsg}</div>
  {#if isChristmas && app.view !== 'viewer'}
    <NieveNavidad plane="front" dark={app.config.theme === 'dark'} paused={!!(app.overlay || app.audioMenu || app.osk.open)} height={SH} />
  {/if}
  <div id="fx-front" aria-hidden="true"></div>
  <div id="flight-layer" aria-hidden="true"></div>
</div>
