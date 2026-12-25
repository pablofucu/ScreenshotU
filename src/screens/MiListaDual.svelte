<script lang="ts">
  import { app } from '../lib/store.svelte';
  import { buildBoard } from '../lib/milista.svelte';
  import { setTitlesTab } from '../lib/controller.svelte';
  import { fmtDur } from '../lib/format';
  import { ICON } from '../lib/icons';
  import Thumb from '../components/Thumb.svelte';

  const titles = $derived(app.platform?.titles ?? []);
  // Las franjas se recalculan al cambiar estados, fijados o la categoría (nunca mezclan categorías).
  const bands = $derived(buildBoard());

  // Solo hay carriles para las franjas con juegos (buildBoard ya descarta las vacías): el espacio se reparte entre ellas.
  const lanes = $derived(bands);

  // Alto del tablero: de debajo de la barra superior (y 86) al final del contenido (644).
  // ROW es el alto base de una fila para repartir; MAXROW, lo más que crece una fila al llenar el alto (portadas grandes).
  const H = 558, GAP = 8, ROW = 100, MAXROW = 150, PER = 5;
  const baseH = $derived(lanes.length ? Math.min(ROW, Math.floor((H - GAP * (lanes.length - 1)) / lanes.length)) : ROW);

  // Filas por carril: 1 por carril y el resto al que más lo necesita.
  const rowsOf = $derived.by(() => {
    const need = lanes.map((l) => ({ want: Math.max(1, Math.ceil(l.items.length / PER)) }));
    const rows: number[] = need.map(() => 1);
    let spare = Math.floor((H - GAP * (lanes.length - 1)) / baseH) - rows.reduce((a, b) => a + b, 0);
    while (spare > 0) {
      let best = -1, bestGap = 0;
      need.forEach((x, i) => {
        const g = x.want - rows[i];
        if (g > bestGap) { best = i; bestGap = g; }
      });
      if (best < 0) break;
      rows[best]++;
      spare--;
    }
    return rows;
  });
  // Portadas grandes: las filas se estiran hasta llenar el tablero (con tope), y la portada ocupa todo el alto.
  const rowH = $derived.by(() => {
    const n = rowsOf.reduce((a, b) => a + b, 0);
    return n ? Math.min(MAXROW, Math.floor((H - GAP * (lanes.length - 1)) / n)) : ROW;
  });

  const coverOf = (i: number) => titles[i]?.cover ?? titles[i]?.shots[0]?.path ?? null;

  const hours = (sec: number) => (sec < 3600 ? fmtDur(sec) : `${Math.round(sec / 3600)} h`);
  const ago = (d: number) =>
    d <= 0 ? 'hoy' : d === 1 ? 'ayer' : d < 30 ? `hace ${d} días`
      : d < 45 ? 'hace 1 mes'
      : d < 345 ? `hace ${Math.min(11, Math.round(d / 30))} meses`
      : `hace ${Math.max(1, Math.round(d / 365))} ${Math.max(1, Math.round(d / 365)) === 1 ? 'año' : 'años'}`;

  /** Mantiene a la vista la portada enfocada dentro de su franja (cada franja se desplaza sola). */
  $effect(() => {
    void app.focus;
    queueMicrotask(() => {
      const el = document.querySelector<HTMLElement>('#screen .it.f');
      const box = el?.closest<HTMLElement>('.its');
      if (!el || !box) return;
      const e = el.getBoundingClientRect(), b = box.getBoundingClientRect();
      const k = e.width / el.offsetWidth || 1;
      const pad = 24 * k;
      if (e.left < b.left + pad) box.scrollTo({ left: box.scrollLeft - (b.left + pad - e.left) / k, behavior: 'smooth' });
      else if (e.right > b.right - pad) box.scrollTo({ left: box.scrollLeft + (e.right - (b.right - pad)) / k, behavior: 'smooth' });
      if (e.top < b.top) box.scrollTo({ top: box.scrollTop - (b.top - e.top) / k, behavior: 'smooth' });
      else if (e.bottom > b.bottom) box.scrollTo({ top: box.scrollTop + (e.bottom - b.bottom) / k, behavior: 'smooth' });
    });
  });
</script>

<div class="board" style="--rh:{rowH}px">
  {#each lanes as band, li (band.key)}
    {@const rows = rowsOf[li]}
    <section class="band st-{band.key}" data-band={band.key} style="--c:{band.color}; height:{rows * rowH}px">
      <div class="lh"><span>{band.label}</span><em>{band.items.length} {band.items.length === 1 ? 'juego' : 'juegos'}</em></div>
      <div class="its" onwheel={(e) => {
        if (!e.deltaY) return;
        const el = e.currentTarget;
        if (el.scrollHeight > el.clientHeight) el.scrollTop += e.deltaY;
        else el.scrollLeft += e.deltaY;
        e.preventDefault();
      }}>
        {#each band.items as it (it.ti)}
          {@const t = titles[it.ti]}
          <div
            class="it fx"
            class:f={app.focus === 'tit' + it.ti}
            data-k="tit{it.ti}"
            data-act="tit:{it.ti}"
          >
            <div class="cv" style={app.pipStyle(app.p, it.ti)}>
              <div class="fc">
                {#if coverOf(it.ti)}
                  <Thumb path={coverOf(it.ti)!} />
                {:else}
                  <div class="noart"><b>{t.name}</b></div>
                {/if}
              </div>
              {#if it.pin}
                <span class="bd pin" title="Fijado">
                  <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 3h6l-1 6 3 3v2h-4v6l-1 1-1-1v-6H7v-2l3-3z" fill="currentColor" /></svg>
                </span>
              {/if}
            </div>
            <div class="tx">
              <b>{t.name}</b>
              {#if !(t.playSeconds ?? 0) && band.key === 'pending'}
                <small>sin empezar</small>
              {:else if it.days < 0 || it.days >= 9999}
                <small>{hours(t.playSeconds ?? 0)}</small>
              {:else}
                <small>{hours(t.playSeconds ?? 0)} · {ago(it.days)}</small>
              {/if}
              {#if it.pin}
                <span class="ptxt">Fijado</span>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    </section>
  {/each}
  {#if !bands.length}
    <button
      type="button"
      class="vacio fx"
      class:f={app.focus === 'list-empty'}
      data-k="list-empty"
      data-act="list-catalog"
      tabindex="-1"
      onclick={() => setTitlesTab('all')}
    >
      <span class="vacio-ic" aria-hidden="true">{@html ICON.collections}</span>
      <h3>Aún no hay juegos en tu lista</h3>
      <p>Marca juegos desde el Catálogo para seguir tu progreso aquí.</p>
      <span class="btn-cat">
        <span class="btn a">A</span> Ir al Catálogo para añadir juegos
      </span>
    </button>
  {/if}
</div>

<style>
  .board {
    position: absolute;
    left: 40px;
    right: 40px;
    top: 86px;
    bottom: calc(var(--stage-h) - var(--content-end));
    display: flex;
    flex-direction: column;
    gap: 8px;
    user-select: none;
  }
  /* Estilo C «Lomo fino»: cada franja es un panel neutro con un lomo fino de su color y el rótulo en horizontal. */
  .band {
    position: relative;
    flex: none;
    border-radius: var(--r-m);
    overflow: hidden;
    background: var(--panel);
    box-shadow: inset 0 1.5px 0 var(--hl), inset 0 0 0 1px var(--hl-ring), var(--sh-1);
    --cf: color-mix(in srgb, var(--c) 72%, var(--ink));
  }
  .band::before {
    content: '';
    position: absolute;
    left: 8px;
    top: 10px;
    bottom: 10px;
    width: 6px;
    border-radius: 3px;
    background: linear-gradient(180deg, var(--c), color-mix(in srgb, var(--c) 55%, var(--face-hi)));
    box-shadow: 0 0 10px color-mix(in srgb, var(--c) 55%, transparent);
  }
  /* «Jugando» lleva un tinte muy suave de su color. */
  .st-playing { background: linear-gradient(90deg, color-mix(in srgb, var(--c) 10%, var(--panel)), var(--panel) 40%); }
  .st-dropped .it:not(.f) { filter: saturate(0.35); opacity: 0.86; }
  .st-dropped .it.f { filter: none; opacity: 1; }
  .lh {
    position: absolute;
    left: 26px;
    top: 0;
    bottom: 0;
    width: 116px;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
  }
  .lh span { font-size: var(--t-l); font-weight: 800; line-height: 1.1; color: var(--cf); }
  .lh em { font-size: var(--t-s); font-weight: 700; font-style: normal; color: var(--ink-2); }
  .its {
    position: absolute;
    left: 144px;
    right: 4px;
    top: 0;
    bottom: 0;
    display: flex;
    flex-wrap: wrap;
    align-content: flex-start;
    align-items: center;
    gap: 8px;
    padding: 4px 6px;
    box-sizing: border-box;
    overflow: hidden;
  }
  .it {
    display: flex;
    flex: none;
    width: calc((100% - 32px) / 5);
    gap: 9px;
    height: calc(var(--rh, 100px) - 8px);
    padding: 4px 10px 4px 4px;
    box-sizing: border-box;
    border-radius: var(--r-s);
    align-items: center;
    cursor: pointer;
    background: var(--glass-in);
    box-shadow: inset 0 1px 0 var(--hl-ring), inset 0 0 0 1px var(--line);
    transition: background 0.15s, box-shadow 0.15s, filter 0.15s, opacity 0.15s;
  }
  .it.f {
    background: var(--glass-chip);
    box-shadow: var(--ring);
    z-index: 2;
  }
  .cv {
    position: relative;
    flex: none;
    height: 100%;
    aspect-ratio: 2 / 3;
    box-sizing: border-box;
    border-radius: var(--r-s);
    transition: transform 0.15s;
  }
  .it.f .cv { transform: scale(1.03); }
  .fc {
    position: relative;
    width: 100%;
    height: 100%;
    border-radius: var(--r-s);
    overflow: hidden;
    background: var(--face);
    box-shadow: 0 0 0 1px var(--line);
  }
  .fc :global(.tin) { width: 100%; height: 100%; object-fit: cover; display: block; }
  .noart {
    position: relative;
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: flex-end;
    padding: 6px;
    box-sizing: border-box;
    text-align: left;
    font-size: var(--t-xs);
    font-weight: 800;
    line-height: 1.15;
    color: var(--on);
    background: linear-gradient(155deg, color-mix(in srgb, var(--p1, var(--v1)) 88%, white) 0%, var(--p1, var(--f1)) 50%, var(--p2, var(--f2)) 100%);
    text-shadow: 0 1px 4px rgba(0, 0, 0, 0.35);
    overflow: hidden;
  }
  .noart::before {
    content: '';
    position: absolute;
    inset: 0;
    pointer-events: none;
    background: radial-gradient(circle at 82% 18%, rgba(255, 255, 255, 0.3), transparent 56%), radial-gradient(circle at 12% 92%, rgba(0, 0, 0, 0.28), transparent 60%);
  }
  .noart b {
    position: relative;
    z-index: 1;
    display: -webkit-box;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .bd {
    position: absolute;
    right: -2px;
    top: -2px;
    width: 18px;
    height: 18px;
    border-radius: var(--r-pill);
    display: flex;
    align-items: center;
    justify-content: center;
    color: white;
    box-shadow: 0 0 0 2px var(--glass-chip);
  }
  .bd svg { width: 12px; height: 12px; }
  .bd.pin { background: var(--g2); }
  .tx {
    flex: 1;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 3px;
    min-width: 0;
  }
  .tx b {
    font-size: var(--t-s);
    font-weight: 800;
    line-height: 1.15;
    color: var(--ink);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .tx small { font-size: var(--t-s); font-weight: 700; color: var(--ink-2); }
  .ptxt {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 3px;
    font-size: var(--t-xs);
    font-weight: 800;
    line-height: 1.1;
  }
  .ptxt { color: var(--g2); }
  .vacio {
    border: none;
    font: inherit;
    margin: auto;
    font-size: var(--t-m);
    color: var(--ink-2);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 16px;
    padding: 28px 36px;
    border-radius: var(--r-m);
    background: linear-gradient(180deg, var(--glass-top) 0%, var(--glass-mid) 46%, var(--glass-bot) 100%);
    box-shadow:
      inset 0 1.5px 0 var(--hl),
      inset 0 0 0 1px var(--hl-ring),
      inset 0 -10px 14px -8px var(--hl-bot),
      0 0 0 1px rgba(95,110,135,.24),
      0 18px 30px -16px rgba(40,50,70,.42);
    cursor: pointer;
    transition: all 0.2s cubic-bezier(0.2, 0.8, 0.3, 1);
  }
  .vacio.f {
    background: var(--glass-chip);
    box-shadow: var(--ring);
    transform: scale(1.02);
  }
  .vacio-ic {
    width: 56px;
    height: 56px;
    display: grid;
    place-items: center;
    color: var(--ink-3);
  }
  .vacio-ic :global(svg) {
    width: 56px;
    height: 56px;
  }
  .vacio h3 {
    margin: 0;
    font: 800 var(--t-xl)/1.2 var(--round);
    color: var(--ink);
  }
  .vacio p {
    margin: 0;
    font-weight: 500;
    font-size: var(--t-m);
    color: var(--ink-2);
  }
  .btn-cat {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: var(--t-m);
    font-weight: 800;
    color: var(--ink);
  }
</style>
