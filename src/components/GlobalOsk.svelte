<script lang="ts">
  // Teclado en pantalla (OSK) global con mando (MDM-8): disposición española con acentos, símbolos,
  // pegar portapapeles y teclas especiales inyectadas por SendInput / FakerInput.
  import { onDestroy, onMount } from 'svelte';
  import { nexusOskInjectKey, nexusOskInjectText } from '../lib/nexus';
  import { closeGlobalOsk, setGlobalOskHandler } from '../lib/nexus.svelte';
  import { blip } from '../lib/sound';
  import Hints from './Hints.svelte';

  let shift = $state(false);
  let symbols = $state(false);
  let buffer = $state('');
  let rIdx = $state(1);
  let cIdx = $state(0);

  const ALPHA_ROWS = [
    ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'],
    ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'],
    ['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', 'ñ'],
    ['z', 'x', 'c', 'v', 'b', 'n', 'm', ',', '.', '-'],
    ['á', 'é', 'í', 'ó', 'ú', 'ü', '¿', '¡', ':', '/'],
  ];

  const SYM_ROWS = [
    ['!', '@', '#', '$', '%', '&', '(', ')', '=', '?'],
    ['[', ']', '{', '}', '<', '>', '+', '*', '_', '\\'],
    ['"', "'", ';', '^', '~', '|', '€', 'º', 'ª', '·'],
  ];

  const SPECIAL_KEYS = ['shift', 'space', 'backspace', 'enter'] as const;
  const NAV_KEYS = ['escape', 'tab', 'left', 'up', 'down', 'right'] as const;

  const rows = $derived(symbols ? SYM_ROWS : ALPHA_ROWS);
  const totalRows = $derived(rows.length + 2);

  function rowLen(r: number): number {
    if (r < rows.length) return rows[r].length;
    if (r === rows.length) return SPECIAL_KEYS.length;
    return NAV_KEYS.length;
  }

  function toggleSymbols() {
    symbols = !symbols;
    rIdx = Math.min(rIdx, totalRows - 1);
    cIdx = Math.min(cIdx, rowLen(rIdx) - 1);
    blip(680);
  }

  async function activateFocused() {
    if (rIdx < rows.length) {
      await typeChar(rows[rIdx][cIdx]);
      return;
    }
    if (rIdx === rows.length) {
      const k = SPECIAL_KEYS[cIdx];
      if (k === 'shift') { shift = !shift; blip(760); }
      else await sendSpecial(k);
      return;
    }
    await sendSpecial(NAV_KEYS[cIdx]);
  }

  function handleCmd(c: string): boolean {
    if (c === 'b') { closeGlobalOsk(); return true; }
    if (c === 'x') { void sendSpecial('space'); return true; }
    if (c === 'y') { void sendSpecial('backspace'); return true; }
    if (c === 'lb') { shift = !shift; blip(760); return true; }
    if (c === 'rb') { toggleSymbols(); return true; }
    if (c === 'view') { void sendSpecial('paste'); return true; }
    if (c === 'menu' || c === 'start') { void sendSpecial('enter'); return true; }
    if (c === 'a') { void activateFocused(); return true; }
    if (c === 'up' || c === 'down') {
      const nextR = (rIdx + (c === 'down' ? 1 : -1) + totalRows) % totalRows;
      const curLen = rowLen(rIdx);
      const nextLen = rowLen(nextR);
      const ratio = curLen > 1 ? cIdx / (curLen - 1) : 0;
      rIdx = nextR;
      cIdx = Math.min(nextLen - 1, Math.round(ratio * (nextLen - 1)));
      blip(520);
      return true;
    }
    if (c === 'left' || c === 'right') {
      const len = rowLen(rIdx);
      cIdx = (cIdx + (c === 'right' ? 1 : -1) + len) % len;
      blip(500);
      return true;
    }
    return true;
  }

  onMount(() => setGlobalOskHandler(handleCmd));
  onDestroy(() => setGlobalOskHandler(null));

  async function typeChar(ch: string) {
    const out = shift ? ch.toUpperCase() : ch;
    shift = false;
    buffer = (buffer + out).slice(-48);
    blip(840);
    await nexusOskInjectText(out).catch(() => {});
  }

  async function sendSpecial(key: string) {
    blip(620);
    if (key === 'backspace') buffer = buffer.slice(0, -1);
    else if (key === 'space') buffer = (buffer + ' ').slice(-48);
    else if (key === 'enter') buffer = '';
    await nexusOskInjectKey(key).catch(() => {});
  }
  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      closeGlobalOsk();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="gosk-back" role="dialog" aria-modal="true" aria-label="Teclado global con mando">
  <div class="gosk-card glass">
    <header class="gosk-head">
      <div>
        <h3>Teclado global (SendInput / FakerInput)</h3>
        <span class="gosk-buf">{buffer || 'Escribe con el mando; las teclas se envían a la ventana activa'}</span>
      </div>
      <div class="gosk-topacts">
        <button type="button" class="gosk-btn" onclick={() => void sendSpecial('paste')}>Pegar (View)</button>
        <button type="button" class="gosk-btn" onclick={toggleSymbols}>{symbols ? 'ABC (RB)' : '#+= (RB)'}</button>
        <button type="button" class="gosk-btn" onclick={closeGlobalOsk}>Cerrar (B)</button>
      </div>
    </header>

    <div class="gosk-grid">
      {#each rows as r, ri (ri)}
        <div class="gosk-row">
          {#each r as ch, ci (ch)}
            <button
              type="button"
              class="gosk-key"
              class:f={rIdx === ri && cIdx === ci}
              onmouseenter={() => { rIdx = ri; cIdx = ci; }}
              onclick={() => { rIdx = ri; cIdx = ci; void typeChar(ch); }}
            >
              {shift ? ch.toUpperCase() : ch}
            </button>
          {/each}
        </div>
      {/each}

      <div class="gosk-row special">
        <button type="button" class="gosk-key wide" class:on={shift} class:f={rIdx === rows.length && cIdx === 0} onmouseenter={() => { rIdx = rows.length; cIdx = 0; }} onclick={() => { rIdx = rows.length; cIdx = 0; shift = !shift; blip(760); }}>Mayús</button>
        <button type="button" class="gosk-key space" class:f={rIdx === rows.length && cIdx === 1} onmouseenter={() => { rIdx = rows.length; cIdx = 1; }} onclick={() => { rIdx = rows.length; cIdx = 1; void sendSpecial('space'); }}>Espacio</button>
        <button type="button" class="gosk-key wide" class:f={rIdx === rows.length && cIdx === 2} onmouseenter={() => { rIdx = rows.length; cIdx = 2; }} onclick={() => { rIdx = rows.length; cIdx = 2; void sendSpecial('backspace'); }}>Borrar</button>
        <button type="button" class="gosk-key wide acc" class:f={rIdx === rows.length && cIdx === 3} onmouseenter={() => { rIdx = rows.length; cIdx = 3; }} onclick={() => { rIdx = rows.length; cIdx = 3; void sendSpecial('enter'); }}>Intro</button>
      </div>

      <div class="gosk-row nav">
        <button type="button" class="gosk-key sm" class:f={rIdx === rows.length + 1 && cIdx === 0} onmouseenter={() => { rIdx = rows.length + 1; cIdx = 0; }} onclick={() => { rIdx = rows.length + 1; cIdx = 0; void sendSpecial('escape'); }}>Esc</button>
        <button type="button" class="gosk-key sm" class:f={rIdx === rows.length + 1 && cIdx === 1} onmouseenter={() => { rIdx = rows.length + 1; cIdx = 1; }} onclick={() => { rIdx = rows.length + 1; cIdx = 1; void sendSpecial('tab'); }}>Tab</button>
        <button type="button" class="gosk-key sm" class:f={rIdx === rows.length + 1 && cIdx === 2} onmouseenter={() => { rIdx = rows.length + 1; cIdx = 2; }} onclick={() => { rIdx = rows.length + 1; cIdx = 2; void sendSpecial('left'); }}>←</button>
        <button type="button" class="gosk-key sm" class:f={rIdx === rows.length + 1 && cIdx === 3} onmouseenter={() => { rIdx = rows.length + 1; cIdx = 3; }} onclick={() => { rIdx = rows.length + 1; cIdx = 3; void sendSpecial('up'); }}>↑</button>
        <button type="button" class="gosk-key sm" class:f={rIdx === rows.length + 1 && cIdx === 4} onmouseenter={() => { rIdx = rows.length + 1; cIdx = 4; }} onclick={() => { rIdx = rows.length + 1; cIdx = 4; void sendSpecial('down'); }}>↓</button>
        <button type="button" class="gosk-key sm" class:f={rIdx === rows.length + 1 && cIdx === 5} onmouseenter={() => { rIdx = rows.length + 1; cIdx = 5; }} onclick={() => { rIdx = rows.length + 1; cIdx = 5; void sendSpecial('right'); }}>→</button>
      </div>
    </div>

    <div class="gosk-hints">
      <Hints list={[['A', 'Escribir', 'a'], ['X', 'Espacio', 'x'], ['Y', 'Borrar', 'y'], ['LB', 'Mayús', 'lb'], ['RB', symbols ? 'ABC' : '#+=', 'rb'], ['B', 'Cerrar', 'b']]} />
    </div>
  </div>
</div>

<style>
  .gosk-back {
    position: fixed; inset: 0; z-index: 98;
    display: grid; place-items: end center; padding: 24px;
    background: color-mix(in srgb, var(--scrim) 55%, transparent);
  }
  .gosk-card {
    width: min(920px, calc(100% - 48px)); padding: 16px 18px;
    border-radius: var(--r-l); background: var(--face-hi);
    border: 1px solid var(--line); box-shadow: var(--sh-3);
    display: flex; flex-direction: column; gap: 12px; color: var(--ink);
  }
  .gosk-card::before, .gosk-card::after { display: none; }
  .gosk-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .gosk-head h3 { margin: 0; font: 800 var(--t-l)/1.1 var(--round); }
  .gosk-buf { font-size: var(--t-s); color: var(--ink-2); }
  .gosk-topacts { display: flex; gap: 8px; }
  .gosk-btn {
    padding: 6px 12px; border-radius: var(--r-m); border: 1px solid var(--line);
    background: var(--face); color: var(--ink); font: 700 12px/1 var(--round); cursor: pointer;
  }
  .gosk-btn:hover { border-color: var(--f1); color: var(--f1); }
  .gosk-grid { display: flex; flex-direction: column; gap: 7px; }
  .gosk-row { display: grid; grid-template-columns: repeat(10, minmax(0, 1fr)); gap: 6px; }
  .gosk-row.special { grid-template-columns: 1.5fr 3.5fr 1.5fr 1.5fr; }
  .gosk-row.nav { grid-template-columns: repeat(6, minmax(0, 1fr)); }
  .gosk-key {
    height: 44px; border-radius: var(--r-m); border: 1px solid var(--line);
    background: var(--glass-in); color: var(--ink);
    font: 800 15px/1 var(--round); cursor: pointer;
    transition: background .12s, border-color .12s, transform .1s;
  }
  .gosk-key.sm { height: 36px; font-size: 13px; }
  .gosk-key:hover, .gosk-key:focus-visible, .gosk-key.f { border-color: var(--f1); background: var(--face); color: var(--f1); outline: none; }
  .gosk-key.f { box-shadow: var(--ring); transform: scale(1.06); z-index: 1; }
  .gosk-key:active { transform: scale(0.96); }
  .gosk-key.on, .gosk-key.acc { background: var(--gf); border-color: transparent; color: var(--on); }
  .gosk-key.on.f, .gosk-key.acc.f { background: var(--gf); color: var(--on); }
  .gosk-hints { display: flex; justify-content: center; padding-top: 6px; border-top: 1px solid var(--line); }
  .gosk-hints :global(.hints) { position: static; transform: none; margin: 0; padding: 0; background: transparent; box-shadow: none; }
</style>
