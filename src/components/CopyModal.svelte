<script lang="ts">
  // Modal nativo de descarga de un juego desde el PC principal:
  // enseña tamaño, carpeta destino recordada, espacio libre, progreso en vivo (MB/s y ETA),
  // cancelar con reanudación y resultado de la sincronización automática de la partida al terminar.
  import { clientMode } from '../lib/ipc';
  import { closeOverlay, fmtBytes } from '../lib/controller.svelte';
  import {
    copying, copyModal, copyModalActions, copyPct, fmtEta, fmtSpeed, runCopyModalAction, saveSync, saveSyncView,
    type CopyModalAction,
  } from '../lib/clientsync.svelte';
  import Hints from './Hints.svelte';

  const hostName = $derived(clientMode?.hostName ?? 'PC principal');
  const activeHere = $derived(copying.id === copyModal.id && !!copying.id);
  const pct = $derived(copyPct());
  const speed = $derived(fmtSpeed(copying.speedBps));
  const eta = $derived(fmtEta(copying.etaSecs));
  const acts = $derived(copyModalActions());
  const needBytes = $derived((copyModal.info?.total ?? 0) + 128 * 1024 * 1024);
  const lowSpace = $derived(copyModal.freeBytes !== null && copyModal.info !== null && copyModal.freeBytes < needBytes);
  const doneSync = $derived(copyModal.done ? saveSyncView(copyModal.id, saveSync.nowMs) : null);
  const doneEntry = $derived(copyModal.done ? saveSync.games[copyModal.id] : undefined);

  function label(a: CopyModalAction): string {
    switch (a) {
      case 'start': return copyModal.dest && copyModal.destExists ? 'Descargar ahora' : 'Elegir carpeta y descargar';
      case 'folder': return copyModal.dest ? 'Cambiar carpeta…' : 'Elegir carpeta…';
      case 'background': return 'Seguir navegando';
      case 'cancel': return 'Cancelar descarga';
      case 'syncsave': return saveSync.busy && saveSync.id === copyModal.id ? 'Sincronizando…' : 'Reintentar sincronización';
      case 'close': return 'Cerrar';
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) closeOverlay(); }}>
  <div class="glass modal cpmod">
    <div class="face">
      <div class="cphead">
        <span class="cpico" class:ok={copyModal.done} aria-hidden="true">
          {#if copyModal.done}
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6L9 17l-5-5" /></svg>
          {:else}
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v12m0 0l-4.5-4.5M12 15l4.5-4.5M4 19h16" /></svg>
          {/if}
        </span>
        <div class="cptit">
          <h2>{copyModal.done ? 'Instalado en este equipo' : activeHere ? 'Descargando juego' : 'Descargar a este equipo'}</h2>
          <p class="msub">{copyModal.name} · desde {hostName}</p>
        </div>
      </div>

      {#if copyModal.loading}
        <div class="cpbox">
          <p class="cpmsg">Calculando el tamaño y los archivos del juego en {hostName}…</p>
        </div>
      {:else if activeHere}
        <div class="cpbox">
          <div class="cpstats">
            <strong class="cppct">{pct} %</strong>
            <span class="cpbytes">{fmtBytes(copying.done)} de {fmtBytes(copying.total)}</span>
          </div>
          <div class="cpbar"><i style="width:{pct}%"></i></div>
          <div class="cpmeta">
            <span>{copying.files > 0 ? `${copying.filesDone} / ${copying.files} archivos` : 'Preparando archivos…'}</span>
            <span>{[speed, eta].filter(Boolean).join(' · ') || '4 hilos en paralelo'}</span>
          </div>
          <p class="cpnote">Puedes seguir navegando mientras se descarga. Si cancelas, lo ya copiado se aprovecha al reanudar.</p>
        </div>
      {:else if copyModal.done}
        <div class="cpbox ok">
          <p class="cpmsg"><b>«{copyModal.name}»</b> ya está listo para jugarse en local en este equipo (sin streaming). Tus partidas, horas y capturas se sincronizarán solas con {hostName}.</p>
          {#if doneSync?.pending}
            <p class="cpnote warn">{doneSync.label} · {doneSync.detail}</p>
          {:else if doneEntry?.status === 'pulled'}
            <p class="cpnote">Partida copiada directamente desde {hostName}.</p>
          {:else if doneEntry?.status === 'none'}
            <p class="cpnote">No había ninguna partida previa guardada en {hostName}.</p>
          {:else if doneSync?.detail}
            <p class="cpnote">{doneSync.detail}</p>
          {/if}
        </div>
      {:else if copyModal.error && !copyModal.info}
        <div class="cpbox err">
          <p class="cpmsg">{copyModal.error}</p>
        </div>
      {:else if copyModal.info}
        <div class="cpbox">
          <div class="cpgrid">
            <div class="cpcell">
              <small>Tamaño a descargar</small>
              <b>{fmtBytes(copyModal.info.total)}</b>
            </div>
            <div class="cpcell">
              <small>Espacio libre en destino</small>
              <b class:bad={lowSpace} class:ok={copyModal.freeBytes !== null && !lowSpace}>
                {copyModal.freeBytes !== null ? fmtBytes(copyModal.freeBytes) : 'Elige una carpeta'}
              </b>
            </div>
          </div>
          <div class="cppath">
            <small>Carpeta de destino</small>
            <span title={copyModal.dest}>{copyModal.dest ? `${copyModal.dest}\\${copyModal.info.folder}` : 'Sin elegir todavía (se recordará para los próximos juegos)'}</span>
          </div>
          {#if copyModal.error}
            <p class="cperr">{copyModal.error}</p>
          {:else}
            <p class="cpnote">Descarga paralela con reanudación automática. Al acabar se vinculará solo con tu biblioteca de {hostName}.</p>
          {/if}
        </div>
      {/if}

      <div class="cpacts">
        {#each acts as act, i (act)}
          <button
            type="button"
            class="cpbtn"
            class:pri={act === 'start' || act === 'syncsave' || act === 'background'}
            class:dan={act === 'cancel'}
            class:f={copyModal.row === i}
            disabled={act === 'syncsave' && saveSync.busy}
            onmousemove={() => { if (copyModal.row !== i) copyModal.row = i; }}
            onclick={() => { copyModal.row = i; runCopyModalAction(act); }}
          >{label(act)}</button>
        {/each}
      </div>
    </div>
  </div>
  <Hints list={[['↑↓', 'Elegir'], ['A', 'Aceptar', 'a'], ['B', activeHere ? 'Segundo plano' : 'Cerrar', 'b']]} />
</div>

<style>
  .cpmod { left: 320px; top: 150px; width: 640px; height: auto; }
  .cpmod .face { padding: 26px 30px 24px; display: flex; flex-direction: column; gap: 16px; }
  .cphead { display: flex; align-items: center; gap: 14px; }
  .cpico { width: 44px; height: 44px; border-radius: var(--r-m); display: grid; place-items: center; flex: none;
    background: color-mix(in srgb, var(--acc) 18%, var(--face)); color: var(--acc); box-shadow: inset 0 1px 0 var(--glass-top), 0 0 0 1px var(--line); }
  .cpico.ok { background: color-mix(in srgb, var(--ok) 18%, var(--face)); color: var(--ok); }
  .cpico svg { width: 22px; height: 22px; }
  .cptit { min-width: 0; flex: 1; }
  .cptit h2 { margin: 0; font-size: var(--t-2xl); font-weight: 800; color: var(--ink); line-height: 1.15; }
  .cptit .msub { margin: 3px 0 0; font-size: var(--t-m); font-weight: 700; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

  .cpbox { padding: 16px 18px; border-radius: var(--r-m); background: var(--glass-in); box-shadow: inset 0 0 0 1px var(--line); display: flex; flex-direction: column; gap: 12px; }
  .cpbox.ok { box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ok) 45%, var(--line)); }
  .cpbox.err { box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--bad) 50%, var(--line)); }
  .cpmsg { margin: 0; font-size: var(--t-m); font-weight: 700; color: var(--ink-2); line-height: 1.45; }
  .cpnote { margin: 0; font-size: var(--t-s); font-weight: 600; color: var(--ink-3); line-height: 1.4; }
  .cpnote.warn { color: var(--warn); }
  .cperr { margin: 0; font-size: var(--t-s); font-weight: 800; color: var(--bad); line-height: 1.35; }

  .cpgrid { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
  .cpcell { display: flex; flex-direction: column; gap: 3px; }
  .cpcell small, .cppath small { font-size: var(--t-xs); font-weight: 800; text-transform: uppercase; letter-spacing: 0.05em; color: var(--ink-3); }
  .cpcell b { font-size: var(--t-xl); font-weight: 800; color: var(--ink); font-variant-numeric: tabular-nums; }
  .cpcell b.ok { color: var(--ok); }
  .cpcell b.bad { color: var(--bad); }
  .cppath { display: flex; flex-direction: column; gap: 4px; padding-top: 8px; border-top: 1px solid var(--line); }
  .cppath span { font-size: var(--t-s); font-weight: 700; color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

  .cpstats { display: flex; justify-content: space-between; align-items: baseline; font-variant-numeric: tabular-nums; }
  .cppct { font-size: 30px; font-weight: 800; color: var(--ink); line-height: 1; }
  .cpbytes { font-size: var(--t-m); font-weight: 700; color: var(--ink-2); }
  .cpbar { height: 12px; border-radius: var(--r-pill); background: var(--line); overflow: hidden; }
  .cpbar i { display: block; height: 100%; border-radius: var(--r-pill); background: var(--gf); transition: width 0.2s ease-out; }
  .cpmeta { display: flex; justify-content: space-between; font-size: var(--t-s); font-weight: 700; color: var(--ink-2); font-variant-numeric: tabular-nums; }

  .cpacts { display: flex; flex-wrap: wrap; gap: 10px; justify-content: flex-end; }
  .cpbtn { height: 42px; padding: 0 18px; border-radius: var(--r-pill); border: 0; cursor: pointer; font: 800 var(--t-m) var(--round, inherit); color: var(--ink-2);
    background: linear-gradient(180deg, var(--face-hi), var(--face)); box-shadow: inset 0 1px 0 var(--glass-top), 0 0 0 1px var(--line); transition: transform 0.12s, box-shadow 0.12s; }
  .cpbtn.pri { color: var(--on); background: var(--gf); box-shadow: inset 0 1.5px 0 rgba(255,255,255,.65), 0 0 0 1px color-mix(in srgb, var(--acc) 55%, white); }
  .cpbtn.dan { color: var(--bad); }
  .cpbtn.f { transform: translateY(-1px); box-shadow: inset 0 1.5px 0 rgba(255,255,255,.8), 0 0 0 2.5px var(--acc), 0 8px 18px -8px color-mix(in srgb, var(--acc) 70%, black); }
  .cpbtn.dan.f { background: var(--bad); color: var(--on); box-shadow: inset 0 1.5px 0 rgba(255,255,255,.7), 0 0 0 2px color-mix(in srgb, var(--bad) 55%, white); }
  .cpbtn:disabled { opacity: 0.55; cursor: default; }
</style>
