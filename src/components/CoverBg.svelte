<script lang="ts">
  // Portada como fondo de un bloque (estantería y carriles de Terminados). Prueba portada → hero → captura
  // y no pinta imagen hasta tener una; el bloque conserva su tamaño mientras tanto. Con `named`, si no carga ninguna,
  // enseña el nombre del juego (clase `nocov`) en vez de un bloque vacío.
  import { untrack } from 'svelte';
  import { app } from '../lib/store.svelte';
  import { backend, thumbNow } from '../lib/backend';
  import type { Title } from '../lib/types';

  let { t, cls = '', style = '', k, act, title, named = false }: { t: Title; cls?: string; style?: string; k?: string; act?: string; title?: string; named?: boolean } = $props();

  const srcs = $derived([t.cover, t.hero, t.shots[0]?.path].filter((x): x is string => !!x));
  let src = $state(untrack(() => (srcs[0] ? (thumbNow(srcs[0]) ?? '') : '')));
  let failed = $state(false);
  $effect(() => {
    const list = srcs;
    void app.artVer;
    const ctl = new AbortController();
    failed = false;
    src = list[0] ? (thumbNow(list[0]) ?? '') : '';
    if (!list.length) { failed = true; return () => ctl.abort(); }
    (async () => {
      for (const p of list) {
        try { const u = await backend.thumb(p, ctl.signal); if (ctl.signal.aborted) return; if (u) { src = u; return; } } catch { if (ctl.signal.aborted) return; }
      }
      if (!src) failed = true;
    })();
    return () => ctl.abort();
  });
</script>

<div class={cls} class:f={!!k && app.focus === k} class:nocov={named && failed && !src} data-k={k} data-act={act} {title} {style} style:background-image={src ? `url("${src}")` : undefined}>{#if named && failed && !src}<span>{t.name}</span>{/if}</div>
