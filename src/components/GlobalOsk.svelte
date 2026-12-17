<script lang="ts">
  // Teclado en pantalla (OSK) global con mando (MDM-8): disposición española con acentos, símbolos,
  // pegar portapapeles y teclas especiales inyectadas por SendInput / FakerInput.
  import { nexusOskInjectKey, nexusOskInjectText } from '../lib/nexus';
  import { closeGlobalOsk } from '../lib/nexus.svelte';
  import { blip } from '../lib/sound';

  let shift = $state(false);
  let symbols = $state(false);
  let buffer = $state('');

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

  const rows = $derived(symbols ? SYM_ROWS : ALPHA_ROWS);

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
</script>

<div class="gosk-back" role="dialog" aria-modal="true" aria-label="Teclado global con mando">
  <div class="gosk-card glass">
    <header class="gosk-head">
      <div>
        <h3>Teclado global (SendInput / FakerInput)</h3>
        <span class="gosk-buf">{buffer || 'Escribe con el mando; las teclas se envían a la ventana activa'}</span>
      </div>
      <div class="gosk-topacts">
        <button type="button" class="gosk-btn" onclick={() => void sendSpecial('paste')}>Pegar</button>
        <button type="button" class="gosk-btn" onclick={() => (symbols = !symbols)}>{symbols ? 'ABC' : '#+='}</button>
        <button type="button" class="gosk-btn" onclick={closeGlobalOsk}>Cerrar (B)</button>
      </div>
    </header>

    <div class="gosk-grid">
      {#each rows as r}
        <div class="gosk-row">
          {#each r as ch}
            <button type="button" class="gosk-key" onclick={() => void typeChar(ch)}>
              {shift ? ch.toUpperCase() : ch}
            </button>
          {/each}
        </div>
      {/each}

      <div class="gosk-row special">
        <button type="button" class="gosk-key wide" class:on={shift} onclick={() => { shift = !shift; blip(760); }}>Mayús</button>
        <button type="button" class="gosk-key space" onclick={() => void sendSpecial('space')}>Espacio</button>
        <button type="button" class="gosk-key wide" onclick={() => void sendSpecial('backspace')}>Borrar</button>
        <button type="button" class="gosk-key wide acc" onclick={() => void sendSpecial('enter')}>Intro</button>
      </div>

      <div class="gosk-row nav">
        <button type="button" class="gosk-key sm" onclick={() => void sendSpecial('escape')}>Esc</button>
        <button type="button" class="gosk-key sm" onclick={() => void sendSpecial('tab')}>Tab</button>
        <button type="button" class="gosk-key sm" onclick={() => void sendSpecial('left')}>←</button>
        <button type="button" class="gosk-key sm" onclick={() => void sendSpecial('up')}>↑</button>
        <button type="button" class="gosk-key sm" onclick={() => void sendSpecial('down')}>↓</button>
        <button type="button" class="gosk-key sm" onclick={() => void sendSpecial('right')}>→</button>
      </div>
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
    width: min(920px, 94vw); padding: 16px 18px;
    border-radius: var(--r-xl); background: var(--glass);
    border: 1px solid var(--edge); box-shadow: var(--sh-l);
    display: flex; flex-direction: column; gap: 12px; color: var(--ink);
  }
  .gosk-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .gosk-head h3 { margin: 0; font: 800 var(--t-lg)/1.1 var(--round); }
  .gosk-buf { font-size: var(--t-sm); color: var(--ink-2); }
  .gosk-topacts { display: flex; gap: 8px; }
  .gosk-btn {
    padding: 6px 12px; border-radius: var(--r-m); border: 1px solid var(--edge);
    background: var(--face); color: var(--ink); font: 700 12px/1 var(--round); cursor: pointer;
  }
  .gosk-btn:hover { border-color: var(--acc); color: var(--acc); }
  .gosk-grid { display: flex; flex-direction: column; gap: 7px; }
  .gosk-row { display: grid; grid-template-columns: repeat(10, minmax(0, 1fr)); gap: 6px; }
  .gosk-row.special { grid-template-columns: 1.5fr 3.5fr 1.5fr 1.5fr; }
  .gosk-row.nav { grid-template-columns: repeat(6, minmax(0, 1fr)); }
  .gosk-key {
    height: 44px; border-radius: var(--r-m); border: 1px solid var(--edge);
    background: var(--glass-in); color: var(--ink);
    font: 800 15px/1 var(--round); cursor: pointer;
    transition: background .12s, border-color .12s, transform .1s;
  }
  .gosk-key.sm { height: 36px; font-size: 13px; }
  .gosk-key:hover, .gosk-key:focus-visible { border-color: var(--acc); background: var(--face); color: var(--acc); outline: none; }
  .gosk-key:active { transform: scale(0.96); }
  .gosk-key.on, .gosk-key.acc { background: var(--acc); border-color: var(--acc); color: var(--on); }
</style>
