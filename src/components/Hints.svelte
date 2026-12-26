<script lang="ts">
  import { IS_TABLET } from '../lib/backend';
  import { ICON } from '../lib/icons';
  import { app } from '../lib/store.svelte';

  let { list }: { list: Array<[string, string, string?]> } = $props();

  let hit = $state('');
  let hitT: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const { key, n } = app.hintPulse;
    if (!n || !key) return;
    hit = key;
    clearTimeout(hitT);
    hitT = setTimeout(() => { hit = ''; }, 150);
    return () => clearTimeout(hitT);
  });
  const normKey = (s: string) => {
    const l = s.toLowerCase();
    return l === 'start' ? 'menu' : l;
  };
  const matchesHint = (b: string, act?: string) =>
    !!hit && (hit === act || b.split('/').some((s) => normKey(s) === hit));
  const matchesGlyph = (k: string) => !!hit && normKey(k) === hit;

  const PS_LABEL: Record<string, string> = {
    LB: 'L1', RB: 'R1', LT: 'L2', RT: 'R2',
  };
  const PS_CLS: Record<string, string> = {
    A: 'ps-x', B: 'ps-o', X: 'ps-sq', Y: 'ps-tr',
  };
  const KBD_LABEL: Record<string, string> = {
    A: 'Intro', B: 'Esc', X: 'X', Y: 'Y',
    LB: 'Q', RB: 'E', LT: 'Z', RT: 'C',
    Start: 'M', View: 'V',
  };
  const SVG_START = '<svg class="gi" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round"><line x1="4" y1="6.5" x2="20" y2="6.5"/><line x1="4" y1="12" x2="20" y2="12"/><line x1="4" y1="17.5" x2="20" y2="17.5"/></svg>';
  const SVG_VIEW = '<svg class="gi" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="11" height="10" rx="2"/><path d="M10 14v4a2 2 0 0 0 2 2h7a2 2 0 0 0 2-2v-7a2 2 0 0 0-2-2h-5"/></svg>';
  const PS_SVG: Record<string, string> = {
    A: '<svg class="gi ps" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round"><line x1="6" y1="6" x2="18" y2="18"/><line x1="18" y1="6" x2="6" y2="18"/></svg>',
    B: '<svg class="gi ps" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2.9"><circle cx="12" cy="12" r="6.5"/></svg>',
    X: '<svg class="gi ps" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2.8" stroke-linejoin="round"><rect x="6" y="6" width="12" height="12" rx="1.4"/></svg>',
    Y: '<svg class="gi ps" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2.8" stroke-linejoin="round"><path d="M12 5.2 19 18H5Z"/></svg>',
  };

  const FACE_ORDER: Record<string, number> = { Y: 0, X: 1, A: 2, B: 3 };
  const SYS_ORDER: Record<string, number> = { Start: 0, View: 1 };

  const mode = $derived(app.inputMode);
  function glyphSvg(k: string): string | null {
    if (mode === 'kbd') return null;
    if (k === 'Start') return SVG_START;
    if (k === 'View') return SVG_VIEW;
    if (mode === 'ps' && PS_SVG[k]) return PS_SVG[k];
    return null;
  }
  function glyphLabel(k: string): string {
    if (mode === 'ps') return PS_LABEL[k] ?? k;
    if (mode === 'kbd') return KBD_LABEL[k] ?? k;
    return k;
  }
  function glyphCls(k: string, shoulder = false): string {
    if (mode === 'kbd') return 'sh kbd';
    if (k === 'Start' || k === 'View') return 'sys-ic';
    if (mode === 'ps') {
      if (PS_CLS[k]) return PS_CLS[k];
      return shoulder ? `sh ${k[1] === 'T' ? 'tr' : 'bu'}` : 'sh';
    }
    if (shoulder) return `sh ${k[1] === 'T' ? 'tr' : 'bu'}`;
    return k.length > 1 ? 'sh' : k.toLowerCase();
  }

  // Dos bloques en escritorio: menús y otros botones a la izquierda, botones frontales (Y, X, A, B) a la derecha.
  const sysList = $derived(
    list
      .filter(([b]) => !(b in FACE_ORDER))
      .sort((a, b) => (SYS_ORDER[a[0]] ?? 10) - (SYS_ORDER[b[0]] ?? 10)),
  );
  const actList = $derived(
    list
      .filter(([b]) => b in FACE_ORDER)
      .sort((a, b) => (FACE_ORDER[a[0]] ?? 9) - (FACE_ORDER[b[0]] ?? 9)),
  );

  // Hints combinados («LB/RB»): el clic en la mitad izquierda del botón lanza la primera acción,
  // el resto (mitad derecha o texto) la segunda. App.svelte lee data-hact al subir el clic.
  function pick(e: MouseEvent, b: string, act?: string) {
    const el = e.currentTarget as HTMLElement;
    if (!act || !b.includes('/')) return;
    const [first, second] = b.split('/').map((s) => s.toLowerCase());
    const r = el.querySelector('.shp, .btn')?.getBoundingClientRect();
    el.dataset.hact = r && e.clientX < r.left + r.width / 2 ? first : second;
  }

  // Tablet: sin botones de mando. Fuera lo que ya hace el dedo (tocar = A, la flecha de arriba = Volver, las
  // flechas de dirección); los pares LB/RB y LT/RT son «‹ etiqueta ›» y el resto, botones con su nombre.
  const TAP = /^(Elegir|Seleccionar|Abrir|Ver juego|Ver racha|Elegir \/ escribir|Escribir|Ver la biblioteca)$/;
  let el = $state<HTMLElement>();
  const inScrim = $derived(!!el?.closest('.scrim, .ovl, .dlg'));
  // Lo que la pantalla ya ofrece en su sitio (flechas del periodo, pestañas, categoría) no se repite abajo.
  let inPlace = $state<Set<string>>(new Set());
  // Sin barra de arriba (visor) no hay flecha de volver: entonces «Volver» se queda abajo.
  let hasBack = $state(true);
  $effect(() => {
    void list;
    const s = new Set<string>();
    // Por acción («lb», «rt»…) y por nombre (la pestaña «Terminados» ya hace lo que «Y Terminados»). «b» no cuenta:
    // la flecha de volver de arriba no sustituye al «Cancelar» de un diálogo.
    for (const n of document.querySelectorAll<HTMLElement>('#screen [data-hact]')) {
      if (n.closest('.hints') || n.dataset.hact === 'b') continue;
      s.add(n.dataset.hact!);
      s.add('@' + (n.textContent ?? '').trim());
    }
    // La tarjeta «Jugar» de la ficha ya lanza el juego.
    if (document.querySelector('#screen [data-act="play"]')) s.add('@Jugar');
    if (document.querySelector('#screen .tsearch')) s.add('@Buscar');
    if (document.querySelector('#screen .ttabs')) { s.add('lt'); s.add('rt'); }
    if (document.querySelector('#screen .stabs')) { s.add('lb'); s.add('rb'); }
    inPlace = s;
    hasBack = !!document.querySelector('.top .cback');
  });
  const shown = (b: string, l: string, act: string) =>
    !inPlace.has('@' + l) && (b.includes('/') ? b.toLowerCase().split('/') : [act]).some((a) => !inPlace.has(a));
  const touch = $derived(
    list.filter(([b, l, act]) => {
      if (!act || !shown(b, l, act)) return false;
      if (b === 'A' && TAP.test(l)) return false;
      if (b === 'B' && !inScrim && hasBack && /^(Volver|Atrás)$/.test(l)) return false;
      return true;
    }),
  );
</script>

{#if IS_TABLET}
  <div class="hints touch" bind:this={el}>
    {#each touch as [b, l, act]}
      {#if b.includes('/')}
        {@const [p, n] = b.split('/').map((s) => s.toLowerCase())}
        <div class="hint pill pair">
          <button type="button" class="tb" data-hact={p} aria-label="{l} anterior">{@html ICON.chevL}</button>
          <span>{l}</span>
          <button type="button" class="tb" data-hact={n} aria-label="{l} siguiente">{@html ICON.chevR}</button>
        </div>
      {:else}
        <button type="button" class="hint pill tap" data-hact={act}>{l}</button>
      {/if}
    {/each}
  </div>
{:else}
  {#snippet glyph(k: string, shoulder = false)}
    {@const svg = glyphSvg(k)}
    <span class="btn {glyphCls(k, shoulder)}" class:hit={matchesGlyph(k)}>{#if svg}{@html svg}{:else}{glyphLabel(k)}{/if}</span>
  {/snippet}
  {#snippet item(b: string, l: string, act?: string)}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div class="hitem" class:hit={matchesHint(b, act)} role="button" tabindex="-1" aria-label={l} data-hact={act ?? ''} onclick={(e) => pick(e, b, act)}>
      {#if b.length > 1 && /^[LR][BT](\/[LR][BT])?$/.test(b)}<span class="shp">{#each b.split('/') as k}{@render glyph(k, true)}{/each}</span>{:else}{@render glyph(b)}{/if}<span>{l}</span>
    </div>
  {/snippet}
  <div class="hints">
    {#if sysList.length}
      <div class="hbar pill sys">
        {#each sysList as [b, l, act]}{@render item(b, l, act)}{/each}
      </div>
    {/if}
    {#if actList.length}
      <div class="hbar pill act">
        {#each actList as [b, l, act]}{@render item(b, l, act)}{/each}
      </div>
    {/if}
  </div>
{/if}
