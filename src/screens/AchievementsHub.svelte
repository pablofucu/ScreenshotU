<script lang="ts">
  // Vitrina global de logros: resumen de toda la biblioteca desde SQLite, agrupación estricta por categoría,
  // últimos desbloqueos y logros más raros. A abre la vitrina del juego; X abre su ficha.
  import { app } from '../lib/store.svelte';
  import { ICON, GLYPH } from '../lib/icons';
  import { catIcon } from '../lib/chiptone';
  import { orderedPlatforms, sectionColor } from '../lib/sections';
  import { formatUnlockDate } from '../lib/achievements.svelte';
  import type { GameAchOverview, GlobalAchItem, Title } from '../lib/types';
  import TopBar from '../components/TopBar.svelte';
  import ChipPane from '../components/ChipPane.svelte';
  import Thumb from '../components/Thumb.svelte';
  import CIcon from '../components/CIcon.svelte';
  import Hints from '../components/Hints.svelte';
  import AchMedal from '../components/AchMedal.svelte';

  type HubTab = 'games' | 'recent' | 'rarest';
  const TABS: Array<[HubTab, string]> = [
    ['games', 'Juegos'],
    ['recent', 'Recientes'],
    ['rarest', 'Más raros'],
  ];

  const TIER_NAME = ['Legendario', 'Ultra raro', 'Raro', 'Poco común', 'Común', 'Sin rareza'];
  const TIER_PLURAL = ['Legendarios', 'Ultra raros', 'Raros', 'Poco comunes', 'Comunes'];
  const TIER_RANGE = ['menos del 5 %', 'del 5 al 12 %', 'del 12 al 25 %', 'del 25 al 50 %', '50 % o más'];
  const tierOf = (p: number | null | undefined) =>
    typeof p !== 'number' ? 5 : p < 5 ? 0 : p < 12 ? 1 : p < 25 ? 2 : p < 50 ? 3 : 4;
  const fmtPct = (p: number) => p.toFixed(1).replace('.', ',') + ' %';

  type ResolvedRef = { pi: number; ti: number; platId: string; platName: string; title: Title };
  const byGame = $derived.by(() => {
    const m = new Map<string, ResolvedRef>();
    app.lib.platforms.forEach((p, pi) => {
      p.titles.forEach((title, ti) => {
        if (title.hidden) return;
        const ref: ResolvedRef = { pi, ti, platId: p.id, platName: p.name, title };
        if (title.gameId && !m.has(title.gameId)) m.set(title.gameId, ref);
        if (!m.has(title.id)) m.set(title.id, ref);
      });
    });
    return m;
  });

  const ov = $derived(app.achOverview);

  type GameCard = { idx: number; ov: GameAchOverview; ref: ResolvedRef; pct: number; complete: boolean };
  type CatGroup = { pi: number; platId: string; platName: string; color: string; unlocked: number; cards: GameCard[] };

  const catGroups = $derived.by((): CatGroup[] => {
    if (!ov?.games.length) return [];
    const buckets = new Map<number, Array<{ ov: GameAchOverview; ref: ResolvedRef }>>();
    for (const g of ov.games) {
      const ref = byGame.get(g.gameId);
      if (!ref) continue;
      let arr = buckets.get(ref.pi);
      if (!arr) { arr = []; buckets.set(ref.pi, arr); }
      arr.push({ ov: g, ref });
    }
    const groups: CatGroup[] = [];
    let idx = 0;
    for (const { p, i: pi } of orderedPlatforms(app.lib.platforms)) {
      const raw = buckets.get(pi);
      if (!raw?.length) continue;
      const cards: GameCard[] = raw.map(({ ov: g, ref }) => ({
        idx: idx++,
        ov: g,
        ref,
        pct: g.total > 0 ? Math.round((g.unlocked / g.total) * 100) : 0,
        complete: g.total > 0 && g.unlocked >= g.total,
      }));
      groups.push({
        pi,
        platId: p.id,
        platName: p.name,
        color: sectionColor(p.id),
        unlocked: cards.reduce((s, c) => s + c.ov.unlocked, 0),
        cards,
      });
    }
    return groups;
  });

  type AchEntry = { idx: number; item: GlobalAchItem; ref: ResolvedRef; color: string };
  function resolveItems(list: GlobalAchItem[] | undefined): AchEntry[] {
    if (!list?.length) return [];
    const out: AchEntry[] = [];
    for (const item of list) {
      const ref = byGame.get(item.gameId);
      if (!ref) continue;
      out.push({ idx: out.length, item, ref, color: sectionColor(ref.platId) });
    }
    return out;
  }

  const recentItems = $derived(resolveItems(ov?.recent));
  const rarestItems = $derived(resolveItems(ov?.rarest));

  const visibleCount = $derived(
    app.achHubTab === 'games'
      ? catGroups.reduce((s, g) => s + g.cards.length, 0)
      : app.achHubTab === 'recent'
        ? recentItems.length
        : rarestItems.length,
  );
  const pctTotal = $derived(ov && ov.totalAchievements > 0 ? Math.round((ov.totalUnlocked / ov.totalAchievements) * 100) : 0);
  const gamesCount = $derived(ov?.games.length ?? 0);
  const activeFocused = $derived(app.focus.startsWith('ah'));
  /** Logros conseguidos por nivel de rareza en toda la biblioteca (0 legendario … 4 común, 5 sin rareza). */
  const levelGot = $derived.by(() => {
    const out = [0, 0, 0, 0, 0, 0];
    for (const g of ov?.games ?? []) g.levels?.forEach(([got], i) => (out[i] += got));
    return out;
  });
  /** Logros que existen por nivel de rareza en toda la biblioteca. */
  const levelTot = $derived.by(() => {
    const out = [0, 0, 0, 0, 0, 0];
    for (const g of ov?.games ?? []) g.levels?.forEach(([, tot], i) => (out[i] += tot));
    return out;
  });
  /** Porcentaje de cada nivel dentro de lo conseguido de un juego, para la franja de colores bajo la portada. */
  function stripe(g: GameAchOverview): Array<[number, number]> {
    const got = (g.levels ?? []).map(([n]) => n);
    const sum = got.reduce((a, b) => a + b, 0);
    return sum ? got.map((n, i) => [i, (n / sum) * 100] as [number, number]).filter(([, w]) => w > 0) : [];
  }
  const focusedGame = $derived.by(() => {
    if (app.achHubTab !== 'games' || !app.focus.startsWith('ah')) return null;
    const i = +app.focus.slice(2);
    for (const g of catGroups) for (const c of g.cards) if (c.idx === i) return c;
    return null;
  });
</script>

<div class="ahub">
  <TopBar crumbs={['Inicio', 'Logros']} />

  <section class="glass ah-medals">
    <div class="face ah-mface">
      <div class="ah-msum">
        <span class="ah-lbl">{@html ICON.trophy}Tu medallero</span>
        <b class="ah-big">{(ov?.totalUnlocked ?? 0).toLocaleString('es-ES')}<small>de {(ov?.totalAchievements ?? 0).toLocaleString('es-ES')}</small><span class="ah-pct">{pctTotal} %</span></b>
        <span class="ah-tbar"><i style="width:{pctTotal}%"></i></span>
        <span class="ah-mline">{gamesCount} {gamesCount === 1 ? 'juego' : 'juegos'} con logros</span>
        <span class="ah-mline">
          {ov?.rareUnlocked ?? 0} muy raros
          {#if ov?.completedGames}<span class="ah-platn"><AchMedal plat size={17} />{ov.completedGames} {ov.completedGames === 1 ? 'platino' : 'platinos'}</span>{/if}
        </span>
        {#if levelGot[5]}<span class="ah-mline soft">{levelGot[5]} sin dato de rareza</span>{/if}
      </div>
      {#each TIER_PLURAL as name, i (i)}
        <div class="ah-med" style="--c:var(--rar-{i})">
          <AchMedal level={i} size={32} dim={!levelGot[i]} />
          <b>{levelGot[i].toLocaleString('es-ES')}</b>
          <span>{name}</span>
          <em>{TIER_RANGE[i]}</em>
          <span class="ah-mp">
            <span class="ah-mbar"><i style="width:{levelTot[i] ? (levelGot[i] / levelTot[i]) * 100 : 0}%"></i></span>
            <small class:done={levelTot[i] > 0 && levelGot[i] === levelTot[i]}>{#if levelTot[i] > 0 && levelGot[i] === levelTot[i]}{@html GLYPH.check}{/if}{levelGot[i]}/{levelTot[i]}</small>
          </span>
        </div>
      {/each}
    </div>
  </section>

  {#if ov && (gamesCount > 0 || recentItems.length > 0)}
    <div class="ah-bar sx">
      <span class="gl vsw">
        {#each TABS as [k, label]}
          <span class="o" class:gem={app.achHubTab === k} data-hact="ahtab:{k}">{label}</span>
        {/each}
      </span>
      {#if focusedGame}
        <span class="ah-note">{focusedGame.ref.title.name}{#if focusedGame.ov.lastUnlockedAt}&nbsp;· último logro {formatUnlockDate(focusedGame.ov.lastUnlockedAt).toLowerCase()}{/if}</span>
      {/if}
    </div>
  {/if}

  {#if app.achOverviewLoading && !ov}
    <div class="glass note-card ah-empty">
      <div class="face">
        <div class="empty">
          {@html ICON.trophy}
          <h3>Cargando logros…</h3>
          <p>Leyendo el progreso guardado de tu biblioteca.</p>
        </div>
      </div>
    </div>
  {:else if !ov}
    <div class="glass note-card ah-empty">
      <div class="face">
        <div class="empty">
          {@html ICON.trophy}
          <h3>No se pudieron cargar los logros</h3>
          <p>Pulsa Y para intentarlo otra vez.</p>
        </div>
      </div>
    </div>
  {:else if (gamesCount === 0 && !recentItems.length)}
    <div class="glass note-card ah-empty">
      <div class="face">
        <div class="empty">
          {@html ICON.trophy}
          <h3>Aún no hay logros registrados</h3>
          <p>Cuando juegues desde el visor a títulos con esquema de logros, aparecerán aquí organizados por categoría.</p>
        </div>
      </div>
    </div>
  {:else}
    <ChipPane>
      {#if app.achHubTab === 'games'}
        {#if !catGroups.length}
          <div class="ah-none">Los logros registrados no corresponden a ningún título visible de la biblioteca actual.</div>
        {:else}
          {#each catGroups as grp (grp.platId)}
            <h3 class="sh">
              <CIcon name={catIcon(grp.platId)} />
              <i class="ah-dot" style="background:{grp.color}"></i>
              {grp.platName}
              <span>{grp.cards.length} {grp.cards.length === 1 ? 'juego' : 'juegos'} · {grp.unlocked.toLocaleString('es-ES')} logros</span>
            </h3>
            <div class="ah-shelf">
              {#each grp.cards as c (c.ref.title.id)}
                {@const art = c.ref.title.cover ?? c.ref.title.shots[0]?.path}
                {@const acc = app.titleAcc(c.ref.pi, c.ref.ti).c}
                <div class="ah-gc">
                  <div
                    class="glass ah-game fx"
                    class:f={app.focus === 'ah' + c.idx}
                    class:done={c.complete}
                    data-k="ah{c.idx}"
                    data-act="ahgame:{c.ref.pi}:{c.ref.ti}"
                    style="--cat:{grp.color};--acc:{acc}"
                  >
                    <div class="face ah-gface">
                      {#if art}<Thumb path={art} />{/if}
                      {#if c.complete}
                        <span class="ah-cup"><AchMedal plat size={34} /></span>
                      {:else}
                        <span class="ah-ring" style="--p:{c.pct}"><b>{c.pct}</b></span>
                      {/if}
                      <span class="ah-stripe">
                        {#each stripe(c.ov) as [lv, w] (lv)}<i style="width:{w}%;background:var(--rar-{lv})"></i>{/each}
                      </span>
                    </div>
                  </div>
                  <b class="ah-gn"><span class="ah-gt">{c.ref.title.name}</span>{#if c.complete}<span class="ah-plat"><AchMedal plat size={13} />Platino</span>{/if}</b>
                  <small class="ah-gm">{c.ov.unlocked} de {c.ov.total} logros</small>
                </div>
              {/each}
            </div>
          {/each}
        {/if}
      {:else}
        {@const items = app.achHubTab === 'recent' ? recentItems : rarestItems}
        {#if !items.length}
          <div class="ah-none">
            {app.achHubTab === 'rarest'
              ? 'Todavía no hay datos de rareza global. Abre la ficha de logros de un juego con conexión para consultarla.'
              : 'Todavía no hay logros desbloqueados.'}
          </div>
        {:else}
          <h3 class="sh">
            {@html ICON.trophy}
            {app.achHubTab === 'recent' ? 'Últimos logros desbloqueados' : 'Logros más raros conseguidos'}
            <span>{items.length}</span>
          </h3>
          <div class="cgrid ah-ugrid">
            {#each items as entry (`${app.achHubTab}:${entry.idx}:${entry.item.appId}:${entry.item.apiName}`)}
              {@const tier = tierOf(entry.item.pct)}
              <div
                class="glass ah-ach fx"
                class:f={app.focus === 'ah' + entry.idx}
                data-k="ah{entry.idx}"
                data-act="ahgame:{entry.ref.pi}:{entry.ref.ti}"
                style="--cat:{entry.color}"
              >
                <div class="face ah-aface">
                  <div class="ah-ico">
                    {#if entry.item.icon}
                      <img src={entry.item.icon} alt="" draggable="false" />
                    {:else}
                      {@html ICON.trophy}
                    {/if}
                  </div>
                  <div class="ah-ai">
                    <div class="ah-atitle">
                      <b>{entry.item.displayName}</b>
                      {#if typeof entry.item.pct === 'number'}
                        <span class="ah-tier" style="--tc:var(--rar-{tier})"><AchMedal level={tier} size={15} />{TIER_NAME[tier]}<span class="ah-ppl">{@html GLYPH.users}{fmtPct(entry.item.pct)}</span></span>
                      {/if}
                    </div>
                    {#if entry.item.description}
                      <div class="ah-adesc">{entry.item.description}</div>
                    {/if}
                    <div class="ah-ameta">
                      <span class="ah-pill"><i style="background:{entry.color}"></i>{entry.ref.platName}</span>
                      <span class="ah-gname">{entry.ref.title.name}</span>
                      <span class="ah-when">{tier < 5 && app.achHubTab === 'rarest' ? TIER_NAME[tier] : formatUnlockDate(entry.item.unlockedAt)}</span>
                    </div>
                  </div>
                </div>
              </div>
            {/each}
          </div>
        {/if}
      {/if}
    </ChipPane>
  {/if}

  <Hints list={[
    ...(visibleCount && activeFocused ? [['A', 'Ver logros', 'a'] as [string, string, string], ['X', 'Ficha del juego', 'x'] as [string, string, string]] : []),
    ...(!ov && !app.achOverviewLoading ? [['Y', 'Reintentar', 'y'] as [string, string, string]] : []),
    ['LB/RB', 'Pestaña', 'lb'],
    ['Start', 'Menú', 'menu'],
    ['B', 'Volver', 'b'],
  ]} />
</div>

<style>
  .ahub {
    position: absolute;
    inset: 0;
  }
  .ah-medals {
    position: absolute;
    left: 48px;
    right: 48px;
    top: 76px;
    height: 184px;
    --r: var(--r-l);
  }
  .ah-mface {
    display: flex;
    gap: 12px;
    padding: 12px 14px 12px 24px;
    box-sizing: border-box;
  }
  .ah-msum {
    width: 274px;
    flex: none;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 2px;
  }
  .ah-lbl {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: var(--t-s);
    font-weight: 800;
    color: var(--ink-2);
    text-transform: uppercase;
    letter-spacing: 0.03em;
  }
  .ah-lbl :global(svg) {
    width: 16px;
    height: 16px;
  }
  .ah-big {
    font-size: 40px;
    font-weight: 800;
    line-height: 1;
    color: var(--ink);
    margin: 2px 0 3px;
    white-space: nowrap;
    display: flex;
    align-items: baseline;
  }
  .ah-big small {
    font-size: var(--t-m);
    font-weight: 700;
    color: var(--ink-2);
    margin-left: 6px;
  }
  .ah-mline {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-2);
  }
  .ah-mline.soft {
    color: var(--ink-3);
  }
  .ah-med {
    flex: 1;
    min-width: 0;
    border-radius: var(--r-m);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: flex-end;
    padding: 6px 12px 9px;
    background: linear-gradient(180deg, transparent 30%, color-mix(in srgb, var(--c) 16%, transparent));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--c) 24%, transparent);
  }
  .ah-med b {
    font-size: 28px;
    font-weight: 800;
    line-height: 1;
    margin-top: 1px;
    color: var(--c);
  }
  .ah-med span {
    font-size: var(--t-s);
    font-weight: 800;
    color: var(--ink);
    margin-top: 2px;
  }
  .ah-med em {
    font-style: normal;
    font-size: var(--t-xs);
    font-weight: 700;
    color: var(--ink-2);
  }
  .ah-pct {
    margin-left: 10px;
    padding: 3px 9px;
    border-radius: 99px;
    vertical-align: middle;
    font-size: var(--t-s);
    font-weight: 800;
    color: var(--rar-0);
    background: color-mix(in srgb, var(--rar-0) 14%, transparent);
  }
  .ah-tbar,
  .ah-mbar {
    display: block;
    height: 6px;
    border-radius: 99px;
    background: color-mix(in srgb, var(--ink-3) 22%, transparent);
    overflow: hidden;
  }
  .ah-tbar {
    margin: 2px 0 6px;
  }
  .ah-tbar i,
  .ah-mbar i {
    display: block;
    height: 100%;
    border-radius: inherit;
  }
  .ah-tbar i {
    background: linear-gradient(90deg, var(--rar-0), var(--rar-1), var(--rar-2), var(--rar-3), var(--rar-4));
  }
  .ah-mbar i {
    background: var(--c);
  }
  .ah-platn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-left: 4px;
    padding: 2px 8px 2px 5px;
    border-radius: 99px;
    color: color-mix(in srgb, var(--arc-azul) 75%, var(--ink));
    background: color-mix(in srgb, var(--arc-azul) 13%, transparent);
  }
  .ah-mp {
    display: flex;
    align-items: center;
    gap: 6px;
    align-self: stretch;
    margin-top: 5px;
  }
  .ah-mbar {
    flex: 1;
  }
  .ah-mp small {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    font-size: var(--t-xs);
    font-weight: 800;
    color: var(--ink-2);
  }
  .ah-mp small.done {
    color: var(--c);
  }
  .ah-bar {
    position: absolute;
    left: 48px;
    right: 48px;
    top: 270px;
    height: 44px;
    display: flex;
    align-items: center;
    gap: 14px;
    z-index: 4;
  }
  .ah-bar .vsw {
    margin: 0;
    gap: 2px;
    padding: 4px;
  }
  .ah-bar .vsw .o {
    display: grid;
    place-items: center;
    padding: 0 14px;
    height: 36px;
    border-radius: var(--r-pill);
    cursor: pointer;
    white-space: nowrap;
    font-size: var(--t-m);
    font-weight: 800;
  }
  .ah-note {
    margin-left: auto;
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ahub :global(.cvp) {
    top: 322px;
    bottom: 94px;
    -webkit-mask: linear-gradient(180deg, transparent 0, #000 10px, #000 calc(100% - 14px), transparent);
    mask: linear-gradient(180deg, transparent 0, #000 10px, #000 calc(100% - 14px), transparent);
  }
  .ahub :global(.cbar) {
    top: 332px;
    bottom: 100px;
  }
  .ahub :global(.cmore) {
    bottom: 66px;
    height: 24px;
  }
  .ahub :global(.cpane) {
    padding-top: 10px;
  }
  .ahub :global(h3.sh) {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 14px 0 10px;
    font-size: var(--t-l);
    font-weight: 800;
    color: var(--ink);
  }
  .ahub :global(h3.sh:first-child) {
    margin-top: 0;
  }
  .ahub :global(h3.sh > svg) {
    width: 18px;
    height: 18px;
    color: var(--accv);
    flex: none;
  }
  .ahub :global(h3.sh span) {
    margin-left: auto;
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-2);
  }
  .ah-dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    flex: none;
    box-shadow: 0 0 0 2px var(--hl-ring);
  }
  .ah-ugrid {
    grid-template-columns: repeat(2, minmax(0, 1fr)) !important;
    gap: 12px !important;
  }
  /* Estantería: una por categoría, portadas en vertical con anillo (o copa de platino) y franja de rareza. */
  .ah-shelf {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 16px 22px;
    padding: 6px 4px 4px;
  }
  .ah-gc {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .ah-game {
    --r: var(--r-m);
    --bw: 4px;
    aspect-ratio: 2 / 3;
  }
  .ah-gface {
    position: relative;
    overflow: hidden;
    background: linear-gradient(155deg, color-mix(in srgb, var(--acc, var(--cat)) 45%, var(--tint-base)), var(--cat));
  }
  .ah-gface :global(img) {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .ah-ring {
    position: absolute;
    right: 8px;
    top: 8px;
    width: 46px;
    height: 46px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background:
      radial-gradient(circle, var(--face-hi) 58%, transparent 60%),
      conic-gradient(var(--arc-naranja), var(--arc-verde) calc(var(--p) * 0.6%), var(--arc-azul) calc(var(--p) * 1%), color-mix(in srgb, var(--ink-3) 22%, var(--face-hi)) 0);
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.22);
  }
  .ah-ring b {
    font-size: var(--t-s);
    font-weight: 800;
    color: var(--ink);
  }
  .ah-cup {
    position: absolute;
    right: 8px;
    top: 8px;
    width: 54px;
    height: 54px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: radial-gradient(circle at 35% 30%, #fff, color-mix(in srgb, var(--arc-azul) 12%, #fff));
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--arc-azul) 55%, #fff), 0 4px 14px color-mix(in srgb, var(--arc-azul) 45%, transparent);
  }
  .ah-stripe {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 7px;
    display: flex;
  }
  .ah-stripe i {
    display: block;
    height: 100%;
  }
  .ah-gn {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 4px;
    font-size: var(--t-m);
    font-weight: 800;
    color: var(--ink);
    min-width: 0;
  }
  .ah-gt {
    flex: 0 1 auto;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ah-plat {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 20px;
    padding: 0 8px 0 4px;
    border-radius: var(--r-pill);
    font-size: var(--t-xs);
    font-weight: 800;
    color: var(--on);
    background: linear-gradient(135deg, color-mix(in srgb, var(--arc-azul) 55%, #fff), var(--arc-azul));
  }
  .ah-gm {
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-2);
  }

  .ah-ach {
    --r: var(--r-m);
    --bw: 5px;
    height: 96px;
  }
  .ah-aface {
    background: var(--face-hi);
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 14px 8px 10px;
    box-sizing: border-box;
  }
  .ah-ico {
    width: 64px;
    height: 64px;
    border-radius: var(--r-s);
    overflow: hidden;
    flex: none;
    display: grid;
    place-items: center;
    background: linear-gradient(150deg, color-mix(in srgb, var(--cat) 26%, var(--tint-base)), color-mix(in srgb, var(--cat) 62%, black));
    color: var(--on);
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, .25);
  }
  .ah-ico img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .ah-ico :global(svg) {
    width: 30px;
    height: 30px;
  }
  .ah-ai {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .ah-atitle {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .ah-atitle b {
    flex: 1;
    min-width: 0;
    font-size: var(--t-m);
    font-weight: 800;
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ah-tier {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px 2px 5px;
    border-radius: var(--r-pill);
    font-size: var(--t-xs);
    font-weight: 800;
    color: var(--tc);
    background: var(--glass-chip);
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--tc) 45%, transparent);
  }
  .ah-ppl {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    margin-left: 4px;
    color: var(--ink-2);
  }
  .ah-adesc {
    font-size: var(--t-s);
    font-weight: 500;
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ah-ameta {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 2px;
    font-size: var(--t-xs);
    font-weight: 700;
    color: var(--ink-3);
  }
  .ah-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 8px;
    border-radius: var(--r-pill);
    background: var(--glass-in);
    color: var(--ink-2);
    flex: none;
  }
  .ah-pill i {
    width: 7px;
    height: 7px;
    border-radius: 50%;
  }
  .ah-gname {
    flex: 1;
    min-width: 0;
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ah-when {
    flex: none;
    color: var(--ink-3);
  }

  .ah-empty {
    left: 300px;
    top: 274px;
  }
  .ah-none {
    padding: 40px 24px;
    text-align: center;
    font-size: var(--t-l);
    font-weight: 600;
    color: var(--ink-2);
  }
</style>
