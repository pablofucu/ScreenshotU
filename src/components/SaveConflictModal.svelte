<script lang="ts">
  // Modal global de conflictos de sincronización de partidas (PC cliente ↔ PC principal).
  // Deja claro qué partida es más reciente, cuál quedará aplicada en ambos equipos y que la otra queda a salvo.
  import {
    closeConflictModal,
    conflictModal,
    conflictModalActions,
    runConflictModalAction,
    type ConflictModalAction,
  } from '../lib/clientsync.svelte';
  import { fmtDelta, when } from '../lib/saves.svelte';

  const acts = $derived(conflictModalActions());
  const localNewer = $derived(conflictModal.localMs > 0 && conflictModal.hostMs > 0 && conflictModal.localMs > conflictModal.hostMs + 2000);
  const hostNewer = $derived(conflictModal.hostMs > 0 && conflictModal.localMs > 0 && conflictModal.hostMs > conflictModal.localMs + 2000);
  const deltaText = $derived.by(() => {
    if (!conflictModal.localMs || !conflictModal.hostMs) return '';
    const diff = Math.abs(conflictModal.localMs - conflictModal.hostMs);
    if (diff < 60_000) return 'Casi a la vez';
    return `${fmtDelta(diff)} más reciente`;
  });

  function meta(act: ConflictModalAction): { label: string; sub: string; primary?: boolean; subtle?: boolean } {
    const host = conflictModal.hostName;
    switch (act) {
      case 'play_local':
        return {
          label: 'Jugar ahora sin sincronizar',
          sub: `Abre el juego con la partida de este PC sin tocar ${host}`,
          primary: !localNewer && !hostNewer,
        };
      case 'push':
        return {
          label: conflictModal.fromLaunch
            ? 'Aplicar la de Este PC en ambos y jugar'
            : 'Aplicar la de Este PC en ambos equipos',
          sub: `Queda activa la de aquí; la de ${host} sigue a salvo en el historial`,
          primary: localNewer || (!hostNewer && !conflictModal.fromLaunch),
        };
      case 'pull':
        return {
          label: conflictModal.fromLaunch
            ? `Aplicar la de ${host} en ambos y jugar`
            : `Aplicar la de ${host} en ambos equipos`,
          sub: `Queda activa la de ${host}; la de aquí sigue a salvo en el historial`,
          primary: hostNewer,
        };
      case 'keep_both_push':
        return {
          label: 'Aplicar la de Este PC y fijar la otra con estrella',
          sub: `Marca la copia de ${host} como fijada para que nunca rote`,
          subtle: true,
        };
      case 'keep_both_pull':
        return {
          label: `Aplicar la de ${host} y fijar la de Este PC con estrella`,
          sub: 'Marca tu copia actual como fijada para que nunca rote',
          subtle: true,
        };
      case 'cancel':
        return {
          label: 'Cancelar',
          sub: conflictModal.fromLaunch ? 'Volver sin abrir el juego' : 'Cerrar sin cambios',
          subtle: true,
        };
    }
  }
</script>

{#if conflictModal.open}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="scm-scrim" onclick={() => closeConflictModal()}>
    <div class="scm-box modal" onclick={(e) => e.stopPropagation()} role="dialog" aria-modal="true" aria-label="Conflicto de partidas" tabindex="-1">
      <div class="scm-head">
        <div class="scm-ico" aria-hidden="true">
          <svg class="ic" viewBox="0 0 24 24">
            <path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" />
            <path d="M3 3v5h5" />
            <path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16" />
            <path d="M16 16h5v5" />
          </svg>
        </div>
        <div>
          <h3>Dos partidas distintas · {conflictModal.name}</h3>
          <p class="scm-msg">Elige cuál quieres dejar aplicada en ambos equipos. La otra no se pierde.</p>
        </div>
      </div>

      <div class="scm-cols">
        <div class="scm-card glass-in" class:newer={localNewer}>
          <div class="scm-k">
            <span>Este PC</span>
            {#if localNewer}<span class="scm-tag ok">Más reciente</span>{/if}
          </div>
          <div class="scm-v">{conflictModal.localMs > 0 ? when(conflictModal.localMs) : 'Sin fecha conocida'}</div>
          <div class="scm-sub">{localNewer && deltaText ? deltaText : hostNewer ? 'Anterior a la del principal' : 'Partida local actual'}</div>
        </div>
        <div class="scm-card glass-in" class:newer={hostNewer}>
          <div class="scm-k">
            <span>{conflictModal.hostName}</span>
            {#if hostNewer}<span class="scm-tag ok">Más reciente</span>{/if}
          </div>
          <div class="scm-v">{conflictModal.hostMs > 0 ? when(conflictModal.hostMs) : 'Sin fecha conocida'}</div>
          <div class="scm-sub">
            {#if hostNewer && deltaText}
              {deltaText}{conflictModal.files > 0 ? ` · ${conflictModal.files} ${conflictModal.files === 1 ? 'archivo' : 'archivos'}` : ''}
            {:else if conflictModal.files > 0}
              {localNewer ? 'Anterior a este PC · ' : ''}{conflictModal.files} {conflictModal.files === 1 ? 'archivo' : 'archivos'}
            {:else}
              {localNewer ? 'Anterior a este PC' : 'Partida en el principal'}
            {/if}
          </div>
        </div>
      </div>

      <div class="scm-acts">
        {#each acts as act, i (act)}
          {@const m = meta(act)}
          <button
            type="button"
            class="scm-btn"
            class:pri={m.primary}
            class:subtle={m.subtle}
            class:f={conflictModal.row === i}
            onmouseenter={() => { conflictModal.row = i; }}
            onclick={() => runConflictModalAction(act)}
          >
            <span class="scm-bl">{m.label}</span>
            <span class="scm-bs">{m.sub}</span>
          </button>
        {/each}
      </div>

      <div class="scm-foot">
        <span><kbd>A</kbd> Elegir</span>
        <span><kbd>B</kbd> Cancelar</span>
      </div>
    </div>
  </div>
{/if}

<style>
  .scm-scrim {
    position: absolute;
    inset: 0;
    z-index: 65;
    background: var(--scrim);
    -webkit-backdrop-filter: var(--blur-panel);
    backdrop-filter: var(--blur-panel);
    display: grid;
    place-items: center;
  }
  .scm-box {
    position: relative;
    width: 656px;
    max-width: calc(100% - 48px);
    padding: var(--s-5) var(--s-5) var(--s-4);
    border-radius: var(--r-l);
    background: linear-gradient(180deg, var(--face-hi), var(--face));
    box-shadow: inset 0 1.5px 0 var(--glass-top), var(--sh-3);
    color: var(--ink);
  }
  .scm-head {
    display: flex;
    align-items: flex-start;
    gap: var(--s-3);
    margin-bottom: var(--s-4);
  }
  .scm-ico {
    flex: none;
    width: 40px;
    height: 40px;
    border-radius: var(--r-m);
    display: grid;
    place-items: center;
    background: var(--warn);
    color: var(--on-warn);
  }
  .scm-head h3 {
    margin: 0 0 var(--s-1);
    font: 800 var(--t-xl)/1.2 var(--round);
  }
  .scm-msg {
    margin: 0;
    font: 500 var(--t-s)/1.35 var(--round);
    color: var(--ink-2);
  }
  .scm-cols {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--s-3);
    margin-bottom: var(--s-4);
  }
  .scm-card {
    padding: var(--s-3) var(--s-4);
    border-radius: var(--r-m);
  }
  .scm-card.newer {
    background: color-mix(in srgb, var(--ok) 12%, var(--tint-base));
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--ok) 48%, var(--line));
  }
  .scm-k {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-2);
    font: 800 var(--t-xs)/1.1 var(--round);
    color: var(--ink-2);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .scm-tag {
    padding: 2px var(--s-2);
    border-radius: var(--r-pill);
    background: var(--ok-f);
    color: var(--on);
    font: 800 var(--t-xs)/1.1 var(--round);
    letter-spacing: 0;
    text-transform: none;
  }
  .scm-v {
    margin-top: var(--s-1);
    font: 800 var(--t-l)/1.2 var(--round);
    color: var(--ink);
  }
  .scm-sub {
    margin-top: var(--s-1);
    font: 500 var(--t-s)/1.25 var(--round);
    color: var(--ink-2);
  }
  .scm-acts {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
  }
  .scm-btn {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    width: 100%;
    padding: var(--s-3) var(--s-4);
    border: 0;
    border-radius: var(--r-m);
    background: var(--glass-in);
    color: var(--ink);
    text-align: left;
    cursor: pointer;
    box-shadow: inset 0 0 0 1px var(--line);
    transition: transform var(--d-2) var(--e-bounce), background var(--d-1) var(--e-soft), box-shadow var(--d-1) var(--e-soft);
  }
  .scm-btn.pri {
    background: color-mix(in srgb, var(--f1) 14%, var(--tint-base));
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--f1) 45%, var(--line));
  }
  .scm-btn.subtle {
    padding: var(--s-2) var(--s-4);
    opacity: 0.9;
  }
  .scm-btn.f {
    background: var(--gf);
    color: var(--on);
    box-shadow: var(--ring);
    transform: scale(1.02);
    opacity: 1;
  }
  .scm-bl {
    font: 800 var(--t-m)/1.2 var(--round);
  }
  .scm-bs {
    font: 500 var(--t-s)/1.25 var(--round);
    color: var(--ink-2);
  }
  .scm-btn.f .scm-bs {
    color: color-mix(in srgb, var(--on) 88%, transparent);
  }
  .scm-foot {
    display: flex;
    justify-content: flex-end;
    gap: var(--s-4);
    margin-top: var(--s-3);
    font: 700 var(--t-s)/1 var(--round);
    color: var(--ink-2);
  }
  .scm-foot kbd {
    display: inline-grid;
    place-items: center;
    min-width: 22px;
    height: 22px;
    padding: 0 var(--s-1);
    margin-right: var(--s-1);
    border-radius: var(--r-pill);
    background: var(--glass-chip);
    box-shadow: inset 0 0 0 1px var(--line);
    font: 800 var(--t-xs)/1 var(--round);
    color: var(--ink);
  }
</style>
