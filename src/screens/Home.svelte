<script lang="ts">
  import { onMount } from 'svelte';
  import { app, accv } from '../lib/store.svelte';
  import { IS_TABLET } from '../lib/backend';
  import { ensureReleasesLoaded, relState, soonestBadge } from '../lib/releases.svelte';
  import { ICON, RAINBOW, tileIcon } from '../lib/icons';
  import { orderedPlatforms, sectionRainbowIdx, type SpaceId } from '../lib/sections';
  import TopBar from '../components/TopBar.svelte';
  import { fmtAgo, fmtDur, fmtShort } from '../lib/format';
  import { GOAL_COL, isHoliday, localDay, type GoalKey } from '../lib/readgoals';
  import CopeteNieve from '../components/racha/CopeteNieve.svelte';
  import Hints from '../components/Hints.svelte';
  import RecentCard from '../components/RecentCard.svelte';
  import ReadCard from '../components/ReadCard.svelte';
  import WeekNew from '../components/WeekNew.svelte';
  import AmbWash from '../components/AmbWash.svelte';

  const DOCK = [
    { n: 'Buscar', ic: ICON.search, kind: 'util' as const, c: 4 },
    { n: 'Añadir juego', ic: ICON.plus, kind: 'util' as const, c: 3 },
    { n: 'Lanzamientos', ic: ICON.calendarDock, kind: 'sec' as const, c: 5, varName: '--arc-anil' },
    { n: 'Deseados', ic: ICON.heartDock, kind: 'sec' as const, c: 6, varName: '--arc-violeta' },
  ];
  const relBadge = $derived(soonestBadge(app.now));
  const wishCount = $derived(relState.items.filter((it) => it.inWishlist).length);
  onMount(() => {
    if (app.config.root && !relState.loaded) void ensureReleasesLoaded();
  });

  const SPACES: ReadonlyArray<{ id: SpaceId; label: string; icKey: string }> = [
    { id: 'album', label: 'Álbum', icKey: 'album' },
    { id: 'stats', label: 'Estadísticas', icKey: 'statsTile' },
    { id: 'logros', label: 'Logros', icKey: 'logros' },
  ];

  const plats = $derived(app.lib.platforms);
  const shown = $derived(orderedPlatforms(plats));

  // Jerarquía 4+3 en fila: 4 teselas grandes (170 px) + separador vertical + 3 espacios medianos (132 px),
  // alineados abajo en y = 264 px y etiquetas alineadas en top: 280 px.
  const CAT_BASE = 264;
  const SP_S = 132;
  const SP_STEP = 148;
  const SP_TOP = CAT_BASE - SP_S; // 132
  const SP_W = (SPACES.length - 1) * SP_STEP + SP_S; // 428
  const DIV_GAP = 36;

  const geo = $derived.by(() => {
    const n = shown.length;
    if (n <= 4) {
      const catS = 170;
      const catStep = 190;
      const catW = n > 0 ? (n - 1) * catStep + catS : 0;
      const totalW = n > 0 ? catW + DIV_GAP + SP_W : SP_W;
      const x0 = Math.round((1280 - totalW) / 2);
      const spX0 = n > 0 ? x0 + catW + DIV_GAP : x0;
      return { catS, catStep, catTop: CAT_BASE - catS, x0, spX0, divX: x0 + catW + DIV_GAP / 2 };
    }
    const maxCatW = 1280 - 76 - DIV_GAP - SP_W;
    const catStep = Math.floor(maxCatW / n);
    const catS = Math.min(170, Math.max(76, catStep - 16));
    const catW = (n - 1) * catStep + catS;
    const totalW = catW + DIV_GAP + SP_W;
    const x0 = Math.round((1280 - totalW) / 2);
    return { catS, catStep, catTop: CAT_BASE - catS, x0, spX0: x0 + catW + DIV_GAP, divX: x0 + catW + DIV_GAP / 2 };
  });

  const totalTitles = $derived(plats.reduce((n, p) => n + p.titles.length, 0));
  const isChristmas = $derived(isHoliday(localDay(app.now.getTime())));

  // «Seguir jugando»
  const CW = 350, CGAP = 34, RW = 440;
  const recent = $derived(app.recent.map((r) => ({ ...r, t: app.lib.platforms[r.pi].titles[r.ti] })));
  // La fila se centra entera: recientes + (si hay) la ficha de metas.
  const rowW = $derived(recent.length * (CW + CGAP) - CGAP + (app.readCard ? CGAP + RW : 0));
  const cx0 = $derived((1280 - rowW) / 2);
  const rx = $derived(cx0 + recent.length * (CW + CGAP));
  const focusRec = $derived(app.focus.startsWith('rec') ? recent[+app.focus.slice(3)] : undefined);
  const focusDockIdx = $derived(app.focus.startsWith('dock') ? +app.focus.slice(4) : -1);
  // Debajo de cada juego, una sola idea: cuándo y las horas («Ayer · 23 h leídas»). Sin capturas.
  function meta(t: (typeof recent)[number]['t'], p: (typeof plats)[number]) {
    const when = t.lastPlayed ? fmtAgo(t.lastPlayed) : t.shots[0] ? `Captura del ${fmtShort(t.shots[0].date)}` : '';
    const read = p.id === 'vn' || p.id === 'jvn';
    const rest = t.playSeconds >= 60 ? `${fmtDur(t.playSeconds)} ${read ? 'leídas' : 'jugadas'}` : p.name;
    return { when, rest };
  }

  const washTarget = $derived.by(() => {
    const f = app.focus;
    if (f.startsWith('plat')) {
      const pi = +f.slice(4);
      if (plats[pi]) return app.pairStyle(app.secPair(pi));
    } else if (f.startsWith('space')) {
      const sp = SPACES[+f.slice(5)];
      if (sp) return app.pairStyle(app.spacePair(sp.id));
    } else if (f.startsWith('rec')) {
      const r = recent[+f.slice(3)];
      if (r) return app.pipStyle(r.pi, r.ti);
    } else if (f.startsWith('dock')) {
      const d = DOCK[+f.slice(4)];
      if (d?.kind === 'sec') return `--p1:${RAINBOW[d.c].c};--p2:${RAINBOW[(d.c + 1) % RAINBOW.length].c}`;
    } else if (f === 'read') {
      const k = (app.homeGoal && app.goalKeys.includes(app.homeGoal) ? app.homeGoal : app.goalKeys[0]) as GoalKey | undefined;
      const g = k ? GOAL_COL[k] : undefined;
      if (g) return `--p1:${g.c};--p2:${g.edge}`;
    }
    return '';
  });
  let homeWash = $state('');
  $effect(() => {
    if (washTarget && !app.overlay) homeWash = washTarget;
  });
</script>

<AmbWash style={homeWash} />
<TopBar crumbs={['Inicio']} pad />

{#if !app.config.root}
  <!-- En la tablet no se elige la carpeta de la biblioteca: es la del PC. -->
  {#if !IS_TABLET}
  <div class="glass welcome fx" class:f={app.focus === 'welcome'} data-k="welcome" data-act="welcome" style="left:240px;top:130px">
    <div class="face">
      <div class="wicon">{@html ICON.import}</div>
      <h2>Elige la carpeta de tu biblioteca</h2>
      <p>Todo lo del visor vive en una sola carpeta, en el disco que quieras:</p>
      <pre>Biblioteca/
  Capturas/PC/Elden Ring/captura1.png
  Partidas/  Grafismos/  Glosario/
  visor.db  config.json</pre>
      <p class="wgo"><span class="btn a">A</span> Elegir carpeta</p>
    </div>
  </div>
  {:else}
  <div class="glass note-card" style="left:240px;top:210px;width:800px">
    <div class="face">
      <h2>La biblioteca del PC aún no está configurada</h2>
      <p>Abre el visor en el PC principal y elige la carpeta de tu biblioteca para verla aquí.</p>
    </div>
  </div>
  {/if}
{:else}
  {#each shown as { p, i }, k (p.id)}
    {@const rbIdx = sectionRainbowIdx(p.id)}
    {@const a = app.platAcc(i)}
    {@const pf = app.pairFill(app.secPair(i))}
    {@const x = geo.x0 + k * geo.catStep}
    <div
      class="glass plat fx"
      class:gold={rbIdx === 2}
      class:f={app.focus === 'plat' + i}
      data-k="plat{i}"
      data-act="plat:{i}"
      data-hero="cat:{p.id}"
      style="left:{x}px;top:{geo.catTop}px;width:{geo.catS}px;height:{geo.catS}px;--acc:{a.c};--accv:{accv(a)};--pc:{RAINBOW[rbIdx].c};--pg:{pf.g1};--pf:{pf.c};--g1:{pf.g1};--g2:{pf.g2};--f1:{pf.c};--f2:{pf.c2}"
    >
      {#if isChristmas && k === 2}<CopeteNieve variant="altar" />{/if}
      <span class="plat-glow" aria-hidden="true"></span>
      <div class="face">{@html tileIcon(p.icon, `hp${i}`)}</div>
    </div>
    <div class="plabel" class:on={app.focus === 'plat' + i} style="left:{x - 8}px;top:280px;width:{geo.catS + 16}px;--pc:{RAINBOW[rbIdx].c};--pf:{pf.c}">
      {p.name}
    </div>
  {/each}

  {#if shown.length > 0}
    <div class="div-v" style="left:{geo.divX}px;top:{Math.max(108, geo.catTop + 22)}px;height:{Math.max(100, CAT_BASE - Math.max(108, geo.catTop + 22) - 12)}px"></div>
  {/if}

  {#each SPACES as sp, si (sp.id)}
    {@const rbIdx = sectionRainbowIdx(sp.id)}
    {@const a = app.spaceAcc(sp.id)}
    {@const pf = app.pairFill(app.spacePair(sp.id))}
    {@const x = geo.spX0 + si * SP_STEP}
    <div
      class="glass plat space fx"
      class:f={app.focus === 'space' + si}
      data-k="space{si}"
      data-act="space:{sp.id}"
      data-hero="space:{sp.id}"
      style="left:{x}px;top:{SP_TOP}px;width:{SP_S}px;height:{SP_S}px;--acc:{a.c};--accv:{accv(a)};--pc:{RAINBOW[rbIdx].c};--pg:{pf.g1};--pf:{pf.c};--g1:{pf.g1};--g2:{pf.g2};--f1:{pf.c};--f2:{pf.c2}"
    >
      <span class="plat-glow" aria-hidden="true"></span>
      <div class="face">{@html tileIcon(sp.icKey, `hs${si}`)}</div>
    </div>
    <div class="plabel sp-lbl" class:on={app.focus === 'space' + si} style="left:{x - 6}px;top:280px;width:{SP_S + 12}px;--pc:{RAINBOW[rbIdx].c};--pf:{pf.c}">
      {sp.label}
    </div>
  {/each}

  {#if totalTitles === 0 && !app.scanning}
    <div class="empty hempty">
      {@html ICON.folder}
      <h3>Sin capturas en esta carpeta</h3>
      <p>Espero <b>Biblioteca/Plataforma/Juego/imagen.png</b>. Puedes cambiar la carpeta desde Ajustes.</p>
    </div>
  {/if}

  {#if recent.length}
    <div class="hsect" style="left:{cx0}px">Seguir jugando</div>
    {#each recent as r, i (r.t.id)}
      {@const x = cx0 + i * (CW + CGAP)}
      {@const m = meta(r.t, app.lib.platforms[r.pi])}
      <div class="glass rcard fx" class:f={app.focus === 'rec' + i} data-k="rec{i}" data-act="rec:{i}" data-hero="game:{r.t.gameId ?? r.t.dir}" style="left:{x}px;--acc:{app.titleAcc(r.pi, r.ti).c};--accv:{accv(app.titleAcc(r.pi, r.ti))};{app.pipStyle(r.pi, r.ti)}">
        <span class="card-glow" aria-hidden="true"></span>
        <RecentCard t={r.t} />
      </div>
      <div class="rmeta" style="left:{x + 4}px">{m.when}{#if m.rest}<span>{m.when ? ' · ' : ''}{m.rest}</span>{/if}</div>
    {/each}
    {#if app.readCard}
      <ReadCard left={rx} w={RW} />
    {/if}
  {:else if totalTitles > 0}
    <div class="hsect" style="left:96px">Seguir jugando</div>
    {#if app.readCard}
      <ReadCard left={1280 - 96 - RW} w={RW} />
    {/if}
    <div class="rnone" style={app.readCard ? `max-width:${1280 - 96 - RW - 96 - 34}px;white-space:normal` : ''}>Aquí aparecerán los juegos a los que juegues desde el visor y los que tengan capturas nuevas.</div>
  {/if}
{/if}

{#if app.config.root}
<div class="hdock">
  {#each DOCK as d, i}
    {#if i === 2}<span class="dsep" aria-hidden="true"></span>{/if}
    {#if !(IS_TABLET && i === 1)}
      {@const tag = i === 2 ? relBadge : i === 3 && wishCount > 0 ? String(wishCount) : ''}
      <div
        class="dbtn fx"
        class:dutil={d.kind === 'util'}
        class:dsec={d.kind === 'sec'}
        class:f={app.focus === 'dock' + i}
        class:dnear={focusDockIdx >= 0 && Math.abs(i - focusDockIdx) === 1}
        data-k="dock{i}"
        data-act="dock:{i}"
        data-hero="dock:{i}"
        title={d.n}
        aria-label={d.n}
        style={d.varName ? `--dc:var(${d.varName});--df:color-mix(in srgb,var(${d.varName}) 78%,black)` : undefined}
      >
        {#if i === 2 && relBadge}<span class="dpip">{relBadge}</span>{/if}
        <span class="dic">{@html d.ic}</span>
        <span class="dexp">
          <span class="din">
            <span class="dlbl">{d.n}</span>
            {#if tag}<span class="dtag">{tag}</span>{/if}
          </span>
        </span>
      </div>
    {/if}
  {/each}
</div>
{/if}

{#if app.config.root}<WeekNew />{/if}

<Hints list={[['A', app.focus === 'read' ? 'Ver racha' : 'Abrir', 'a'], ...(app.focus === 'read' && app.goalKeys.length > 1 ? [['LB/RB', 'Otra racha', 'lb'] as [string, string, string]] : []), ...(focusRec?.t.launchable ? [['X', 'Jugar', 'x'] as [string, string, string]] : []), ['Start', 'Menú', 'menu']]} />
