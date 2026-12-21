<script lang="ts">
  // Monitor compacto de hooks en vivo (Propuesta 1 · no bloqueante):
  // se ancla arriba a la derecha con `allow_focus = false` (WS_EX_NOACTIVATE) para poder clicar o pulsar
  // Espacio/Enter en la novela y ver en tiempo real que hilo parpadea con el dialogo actual.
  import type { ThreadInfo } from '../lib/novel-types';
  import { evaluateHookThread, type HookEval } from './overlay-helpers';

  let {
    threads,
    texts,
    flashAt,
    selected,
    nameThread,
    gameName,
    connected,
    logs = [],
    style = '',
    el = $bindable<HTMLElement | undefined>(undefined),
    onselect,
    onselectname,
    oninsertcode,
    onopenadvanced,
    onclose,
    onfocuschange,
  }: {
    threads: ThreadInfo[];
    texts: Record<string, string>;
    flashAt: Record<string, number>;
    selected: string | null;
    nameThread: string | null;
    gameName: string | null;
    connected: boolean;
    logs?: string[];
    style?: string;
    el?: HTMLElement | undefined;
    onselect: (key: string) => void;
    onselectname: (key: string) => void;
    oninsertcode: (code: string) => Promise<void>;
    onopenadvanced: () => void;
    onclose: () => void;
    onfocuschange: (focused: boolean) => void;
  } = $props();

  let showNoise = $state(false);
  let codeInput = $state('');
  let inputFocused = $state(false);
  let inserting = $state(false);
  let codeEl = $state<HTMLInputElement | undefined>();

  interface RankedThread {
    t: ThreadInfo;
    text: string;
    ev: HookEval;
    flashing: boolean;
  }

  let nowTick = $state(Date.now());
  $effect(() => {
    const id = window.setInterval(() => {
      nowTick = Date.now();
    }, 350);
    return () => clearInterval(id);
  });

  const ranked = $derived.by((): RankedThread[] => {
    return threads
      .map((t) => {
        const text = texts[t.key] ?? t.last ?? '';
        const ev = evaluateHookThread(t, text, gameName);
        const lastFlash = flashAt[t.key] ?? 0;
        return { t, text, ev, flashing: nowTick - lastFlash < 900 };
      })
      .sort((a, b) => {
        if (a.t.key === selected) return -1;
        if (b.t.key === selected) return 1;
        if (a.ev.isNoise !== b.ev.isNoise) return a.ev.isNoise ? 1 : -1;
        if (b.ev.score !== a.ev.score) return b.ev.score - a.ev.score;
        return (flashAt[b.t.key] ?? 0) - (flashAt[a.t.key] ?? 0) || b.t.lines - a.t.lines;
      });
  });

  const candidates = $derived(ranked.filter((x) => !x.ev.isNoise || x.t.key === selected || x.t.key === nameThread));
  const noiseList = $derived(ranked.filter((x) => x.ev.isNoise && x.t.key !== selected && x.t.key !== nameThread));
  const visible = $derived(showNoise ? [...candidates, ...noiseList] : candidates);
  const lastError = $derived.by(() => {
    for (let i = logs.length - 1; i >= 0; i--) {
      const m = logs[i];
      if (/^(?:error\b|no se encuentra|no se pudo|falta\b|acceso)/i.test(m) || /no se ha conectado|bloquea|antivirus|visual c\+\+/i.test(m)) {
        return m;
      }
    }
    return '';
  });

  async function submitCode() {
    const c = codeInput.trim();
    if (!c || inserting) return;
    inserting = true;
    try {
      await oninsertcode(c);
      codeInput = '';
      codeEl?.blur();
    } finally {
      inserting = false;
    }
  }

  function handleInputFocus(v: boolean) {
    inputFocused = v;
    onfocuschange(v);
  }

  function handleInputKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      codeEl?.blur();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      e.stopPropagation();
      void submitCode();
    }
  }
</script>

<aside class="ov-hook-float" bind:this={el} {style} aria-label="Monitor de hooks en vivo">
  <header class="ov-hk-head">
    <svg class="ov-ic" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
      <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
    </svg>
    <strong>Hooks en vivo</strong>
    <span class="ov-hk-pill" class:focus-on={inputFocused}>
      {inputFocused ? 'Teclado activo' : 'Sin bloquear el juego'}
    </span>
    <span style="flex:1"></span>
    <button type="button" class="ov-btn" onclick={onopenadvanced} title="Abrir filtros, personajes y búsqueda de hooks">
      Avanzado
    </button>
    <button type="button" class="ov-btn" onclick={onclose} aria-label="Cerrar monitor de hooks">
      <svg class="ov-ic" viewBox="0 0 24 24" aria-hidden="true">
        <line x1="18" y1="6" x2="6" y2="18" />
        <line x1="6" y1="6" x2="18" y2="18" />
      </svg>
    </button>
  </header>

  <div class="ov-hk-tip" class:err={!connected && !!lastError}>
    {#if connected}
      Haz clic en el juego o pulsa <b>Espacio / Enter</b> para avanzar una frase y ver qué hilo parpadea.
    {:else if lastError}
      {lastError}
    {:else}
      Conectando LunaHook con el proceso del juego en segundo plano…
    {/if}
  </div>

  <div class="ov-hk-list">
    {#if visible.length === 0}
      <p class="ov-hk-empty">
        {#if !connected && lastError}
          Pulsa <b>Avanzado</b> para ver la consola completa de LunaHook.
        {:else if noiseList.length > 0}
          Aún no hay diálogo japonés. Avanza una frase en el juego para ver los candidatos.
        {:else}
          Sin hilos activos todavía. Inicia o carga partida en la novela.
        {/if}
      </p>
    {:else}
      {#each visible as item (item.t.key)}
        {@const isSel = item.t.key === selected}
        {@const isName = item.t.key === nameThread}
        <div
          class="ov-hk-row"
          class:selected={isSel}
          class:flashing={item.flashing}
          class:noise={item.ev.isNoise}
        >
          <div class="ov-hk-row-top">
            <span class="ov-hk-dot" class:live={item.t.live}></span>
            <span class="ov-hk-name" title={item.t.code}>{item.t.name || item.t.code}</span>
            <span
              class="ov-hk-score"
              class:good={item.ev.level === 'good'}
              class:mid={item.ev.level === 'maybe' || item.ev.level === 'name'}
            >
              {item.ev.label}
            </span>
            {#if isName}
              <span class="ov-hk-score mid">Nombre</span>
            {/if}
            <span style="flex:1"></span>
            <span class="ov-hk-cnt">{item.t.lines}</span>
          </div>
          <div class="ov-hk-preview" lang="ja">{item.text || '—'}</div>
          <div class="ov-hk-acts">
            <button
              type="button"
              class="ov-btn"
              class:on={isSel}
              onclick={() => onselect(item.t.key)}
            >
              {isSel ? 'Activo · Guardado' : 'Usar y guardar'}
            </button>
            <button
              type="button"
              class="ov-btn"
              class:on={isName}
              onclick={() => onselectname(item.t.key)}
            >
              {isName ? 'Quitar nombre' : 'Hilo nombre'}
            </button>
          </div>
        </div>
      {/each}
    {/if}

    {#if noiseList.length > 0}
      <button type="button" class="ov-hk-noise-btn" onclick={() => (showNoise = !showNoise)}>
        {showNoise ? 'Ocultar ruido filtrado' : `Mostrar ruido filtrado (${noiseList.length})`}
      </button>
    {/if}
  </div>

  <div class="ov-hk-foot">
    <div class="ov-hk-code-row">
      <input
        bind:this={codeEl}
        type="text"
        class="ov-hk-input"
        placeholder="Código H manual (ej. /HW-4@41A2C0)…"
        bind:value={codeInput}
        onfocus={() => handleInputFocus(true)}
        onblur={() => handleInputFocus(false)}
        onkeydown={handleInputKeydown}
      />
      <button type="button" class="ov-btn on" disabled={!codeInput.trim() || inserting} onclick={() => void submitCode()}>
        Añadir
      </button>
    </div>
    <span class="ov-hk-fnote">
      {inputFocused ? 'Foco de teclado activo · Enter o Esc devuelve el foco al juego' : 'Sin robar foco · clic y teclado siguen yendo al juego'}
    </span>
  </div>
</aside>
