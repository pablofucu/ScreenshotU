<script lang="ts">
  // Modal global de conflictos de sincronización de partidas (PC cliente ↔ PC principal).
  // Navegable con mando (arriba/abajo, A, B), teclado y ratón desde cualquier pantalla.
  import {
    closeConflictModal,
    conflictModal,
    conflictModalActions,
    runConflictModalAction,
    type ConflictModalAction,
  } from '../lib/clientsync.svelte';
  import { when } from '../lib/saves.svelte';

  const acts = $derived(conflictModalActions());
  const localNewer = $derived(conflictModal.localMs > 0 && conflictModal.hostMs > 0 && conflictModal.localMs > conflictModal.hostMs + 2000);
  const hostNewer = $derived(conflictModal.hostMs > 0 && conflictModal.localMs > 0 && conflictModal.hostMs > conflictModal.localMs + 2000);

  function meta(act: ConflictModalAction): { label: string; sub: string; primary?: boolean } {
    const host = conflictModal.hostName;
    switch (act) {
      case 'play_local':
        return {
          label: 'Jugar sin sincronizar',
          sub: 'Usa tu partida de este PC tal cual, sin tocar el PC principal',
          primary: true,
        };
      case 'push':
        return {
          label: conflictModal.fromLaunch
            ? `Subir mi partida a ${host} y jugar`
            : `Usar partida de este PC (sobrescribir en ${host})`,
          sub: `Envía tu partida actual a ${host}; allí se guarda copia previa`,
          primary: !conflictModal.fromLaunch,
        };
      case 'pull':
        return {
          label: conflictModal.fromLaunch
            ? `Bajar partida de ${host} y jugar`
            : `Usar partida de ${host} (sobrescribir aquí)`,
          sub: `Trae la partida de ${host} a este PC; aquí se guarda copia previa`,
        };
      case 'keep_both_push':
        return {
          label: 'Conservar ambas y subir la de este PC',
          sub: `Fija la copia de ${host} en el historial y sobrescribe allí con la de aquí`,
        };
      case 'keep_both_pull':
        return {
          label: `Conservar ambas y bajar la de ${host}`,
          sub: `Fija tu copia actual en el historial y aplica la de ${host} aquí`,
        };
      case 'cancel':
        return {
          label: 'Cancelar',
          sub: conflictModal.fromLaunch ? 'Volver sin abrir el juego' : 'Cerrar sin cambios',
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
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round">
            <path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" />
            <path d="M3 3v5h5" />
            <path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16" />
            <path d="M16 16h5v5" />
          </svg>
        </div>
        <div>
          <h3>Partidas distintas · {conflictModal.name}</h3>
          <p class="scm-msg">{conflictModal.message}</p>
        </div>
      </div>

      <div class="scm-cols">
        <div class="scm-card" class:newer={localNewer}>
          <div class="scm-k">
            <span>Este PC</span>
            {#if localNewer}<span class="scm-tag">Más reciente</span>{/if}
          </div>
          <div class="scm-v">{conflictModal.localMs > 0 ? when(conflictModal.localMs) : 'Sin fecha conocida'}</div>
        </div>
        <div class="scm-card" class:newer={hostNewer}>
          <div class="scm-k">
            <span>{conflictModal.hostName}</span>
            {#if hostNewer}<span class="scm-tag">Más reciente</span>{/if}
          </div>
          <div class="scm-v">{conflictModal.hostMs > 0 ? when(conflictModal.hostMs) : 'Sin fecha conocida'}</div>
          {#if conflictModal.files > 0}
            <div class="scm-sub">{conflictModal.files} {conflictModal.files === 1 ? 'archivo' : 'archivos'} en copia</div>
          {/if}
        </div>
      </div>

      <div class="scm-acts">
        {#each acts as act, i (act)}
          {@const m = meta(act)}
          <button
            type="button"
            class="scm-btn"
            class:pri={m.primary}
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
    background: rgba(16, 20, 28, 0.62);
    -webkit-backdrop-filter: blur(8px);
    backdrop-filter: blur(8px);
    display: grid;
    place-items: center;
  }
  .scm-box {
    width: 640px;
    max-width: calc(100% - 48px);
    padding: 22px 24px 18px;
    border-radius: var(--r-l);
    background: linear-gradient(180deg, var(--face-hi), var(--face));
    box-shadow: inset 0 1.5px 0 var(--glass-top), 0 0 0 1px var(--line), 0 28px 56px -18px rgba(10, 14, 24, 0.68);
    color: var(--ink);
  }
  .scm-head {
    display: flex;
    align-items: flex-start;
    gap: 14px;
    margin-bottom: 14px;
  }
  .scm-ico {
    flex: none;
    width: 38px;
    height: 38px;
    border-radius: var(--r-m);
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--warn) 18%, transparent);
    color: var(--warn);
  }
  .scm-ico svg {
    width: 20px;
    height: 20px;
  }
  .scm-head h3 {
    margin: 0 0 4px;
    font-size: var(--t-l);
    font-weight: 800;
    line-height: 1.2;
  }
  .scm-msg {
    margin: 0;
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-2);
    line-height: 1.35;
  }
  .scm-cols {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
    margin-bottom: 14px;
  }
  .scm-card {
    padding: 10px 12px;
    border-radius: var(--r-m);
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .scm-card.newer {
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--acc) 55%, var(--line));
  }
  .scm-k {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: var(--t-s);
    font-weight: 800;
    color: var(--ink-3);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .scm-tag {
    padding: 2px 7px;
    border-radius: var(--r-pill);
    background: color-mix(in srgb, var(--acc) 18%, transparent);
    color: var(--acc);
    font-size: 10px;
    letter-spacing: 0.02em;
    text-transform: none;
  }
  .scm-v {
    margin-top: 4px;
    font-size: var(--t-m);
    font-weight: 800;
    color: var(--ink);
  }
  .scm-sub {
    margin-top: 2px;
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-3);
  }
  .scm-acts {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .scm-btn {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    width: 100%;
    padding: 10px 14px;
    border: 0;
    border-radius: var(--r-m);
    background: var(--well);
    color: var(--ink);
    text-align: left;
    cursor: pointer;
    box-shadow: inset 0 0 0 1px var(--line);
    transition: transform 0.12s ease, background 0.12s ease, box-shadow 0.12s ease;
  }
  .scm-btn.pri {
    background: color-mix(in srgb, var(--acc) 16%, var(--well));
    box-shadow: inset 0 0 0 1.5px color-mix(in srgb, var(--acc) 45%, var(--line));
  }
  .scm-btn.f {
    background: var(--acc);
    color: var(--on);
    box-shadow: 0 0 0 2.5px var(--face), 0 0 0 5px var(--acc), 0 10px 22px -10px rgba(0, 0, 0, 0.45);
    transform: translateY(-1px);
  }
  .scm-bl {
    font-size: var(--t-m);
    font-weight: 800;
    line-height: 1.2;
  }
  .scm-bs {
    font-size: var(--t-s);
    font-weight: 600;
    color: var(--ink-3);
    line-height: 1.25;
  }
  .scm-btn.f .scm-bs {
    color: color-mix(in srgb, var(--on) 85%, transparent);
  }
  .scm-foot {
    display: flex;
    justify-content: flex-end;
    gap: 16px;
    margin-top: 12px;
    font-size: var(--t-s);
    font-weight: 700;
    color: var(--ink-3);
  }
  .scm-foot kbd {
    display: inline-grid;
    place-items: center;
    min-width: 20px;
    height: 20px;
    padding: 0 5px;
    margin-right: 4px;
    border-radius: var(--r-pill);
    background: var(--well);
    box-shadow: inset 0 0 0 1px var(--line);
    font-family: inherit;
    font-size: 11px;
    font-weight: 800;
    color: var(--ink);
  }
</style>
