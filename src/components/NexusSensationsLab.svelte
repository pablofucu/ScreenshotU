<script lang="ts">
  // Sensaciones del mando en 2 niveles estilo cristal Wii U (PYP-7):
  // Nivel 1 (Sencillo: 6 perfiles rápidos + intensidad háptica + prueba combinada)
  // Nivel 2 (Modo avanzado: Trigger Lab L2/R2, Audio Haptics USB/BT + Audio del mando, Pruebas separadas).
  import Hints from './Hints.svelte';
  import { ic, SET_ICON } from '../lib/icons';
  import {
    HAPTIC_INTENSITY_STEPS,
    SENSATION_PROFILES,
    TRIGGER_PRESET_LABEL,
    applySensationProfile,
    applyTriggerPreset,
    closeSensationsLab,
    detectHapticIntensity,
    detectSensationProfile,
    fireQuickRumble,
    nx,
    resetSensations,
    saveAudioHaptics,
    saveTriggerLab,
    setHapticIntensity,
    setSensationsAdvTab,
    setSensationsLevel,
    testAudioHaptics,
    testCombinedSensations,
    testGripRumble,
    testTriggerLab,
  } from '../lib/nexus.svelte';

  const TRIGGER_PRESETS = [
    { id: 'native', label: 'Nativo del juego', sub: 'Cede los gatillos al juego' },
    { id: 'off', label: 'Sin efecto', sub: 'Gatillos suaves estándar' },
    { id: 'rumble', label: 'Automático (Rumble)', sub: 'Vibración del juego en gatillos' },
    { id: 'shooter_precision', label: 'Shooter · Precisión', sub: 'L2 firme + R2 clic de arma' },
    { id: 'shooter_auto', label: 'Shooter · Automática', sub: 'L2 firme + R2 ráfaga vibrante' },
    { id: 'racing', label: 'Conducción', sub: 'Freno progresivo + acelerador' },
    { id: 'bow', label: 'Arco / Aventura', sub: 'Tensión creciente al tensar' },
    { id: 'competitive', label: 'Competitivo (Hair)', sub: 'Recorrido corto y clic rápido' },
  ];

  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.sliders);

  const tl = $derived(nx.triggers);
  const ah = $derived(nx.haptics);
  const engineOn = $derived(nx.engine?.engineRunning === true);
  const firstCtrl = $derived(nx.controllers[0] ?? null);

  const activeProfileId = $derived(detectSensationProfile(tl, ah));
  const activeProfile = $derived(SENSATION_PROFILES.find((p) => p.id === activeProfileId) ?? null);
  const activeIntensityId = $derived(detectHapticIntensity(ah));
  const activeIntensity = $derived(HAPTIC_INTENSITY_STEPS.find((s) => s.id === activeIntensityId) ?? HAPTIC_INTENSITY_STEPS[0]);
  const triggerLabel = $derived(TRIGGER_PRESET_LABEL[tl.enabled ? tl.presetId : 'native'] ?? 'Personalizado');

  const lForce = $derived(tl.enabled && tl.leftActive ? tl.left.forcePercent : tl.enabled && tl.leftGameRumble ? 45 : 0);
  const rForce = $derived(tl.enabled && tl.rightActive ? tl.right.forcePercent : tl.enabled && tl.rightGameRumble ? 45 : 0);
  const hStrengthBar = $derived(ah.enabled ? Math.min(100, Math.round((ah.gainPercent / 150) * 100)) : 0);

  function setTriggerSide(
    side: 'left' | 'right',
    patch: Partial<{ mode: string; startPercent: number; wallPercent: number; forcePercent: number }>,
  ) {
    const next = {
      ...tl,
      enabled: true,
      leftActive: true,
      rightActive: true,
      presetId: 'custom',
      [side]: { ...tl[side], ...patch },
    };
    if (next.linked && side === 'left') next.right = { ...next.left };
    void saveTriggerLab(next);
  }

  const hints = $derived.by((): [string, string, string][] => {
    if (nx.sensationsLevel === 'simple') {
      const list: [string, string, string][] = [
        ['LB/RB', 'Modo avanzado', 'rb'],
        nx.sensationsSimpleZone === 'intensity' ? ['←/→', 'Intensidad', 'dpad'] : ['A', 'Aplicar perfil', 'a'],
        ['X', 'Probar en mando', 'x'],
        ['Y', 'Nativo', 'y'],
        ['B', 'Cerrar', 'b'],
      ];
      return list;
    }
    return [
      ['LB/RB', 'Cambiar pestaña', 'rb'],
      ['X', nx.sensationsTab === 'triggers' ? 'Probar gatillos' : nx.sensationsTab === 'haptics' ? 'Probar háptica' : 'Barrido HID', 'x'],
      ['Y', 'Nativo', 'y'],
      ['B', 'Volver a Sencillo', 'b'],
    ];
  });
</script>

<div class="scrim nxs-scrim" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) closeSensationsLab(); }}>
  <div class="glass modal nxs-win" role="dialog" aria-modal="true" aria-label="Sensaciones del mando">
    <div class="face nxs-face">
      <header class="nxs-head">
        <div class="nxs-title">
          <div class="nxs-ico">{@html I('sliders')}</div>
          <div>
            <h2>Sensaciones</h2>
            <p>Gatillos adaptativos L2/R2, Audio Haptics HD (USB/BT) y vibración en 2 niveles.</p>
          </div>
        </div>
        <div class="nxs-badges">
          <span class="nxs-tag" class:ok={engineOn} class:warn={!engineOn}>
            {engineOn ? 'Motor activo' : 'Motor detenido'}
          </span>
          {#if firstCtrl}
            <span class="nxs-tag acc">
              {firstCtrl.displayName} · {firstCtrl.connectionType === 'BT' ? 'BT' : 'USB'}
            </span>
          {:else}
            <span class="nxs-tag">Sin mando conectado</span>
          {/if}
        </div>
      </header>

      <!-- Hero en vivo -->
      <div class="glass-in nxs-hero">
        <div class="nxs-hero-info">
          <span class="nxs-hero-lbl">Configuración activa</span>
          <strong>{activeProfile ? activeProfile.label : 'Ajuste personalizado'}</strong>
          <small>
            {activeProfile
              ? activeProfile.sub
              : `Gatillos: ${triggerLabel} · Háptica HD: ${ah.enabled ? `${ah.gainPercent}% (${ah.bassFocus})` : 'Apagada'}`}
          </small>
        </div>

        <div class="nxs-meters" aria-hidden="true">
          <div class="nxs-meter">
            <div class="nxs-mhead"><span>Gatillo L2</span><b>{tl.enabled && tl.leftActive ? `${lForce}%` : triggerLabel}</b></div>
            <div class="nxs-bar"><i style="width:{lForce}%"></i></div>
          </div>
          <div class="nxs-meter">
            <div class="nxs-mhead"><span>Gatillo R2</span><b>{tl.enabled && tl.rightActive ? `${rForce}%` : triggerLabel}</b></div>
            <div class="nxs-bar"><i style="width:{rForce}%"></i></div>
          </div>
          <div class="nxs-meter">
            <div class="nxs-mhead"><span>Háptica HD</span><b>{activeIntensity.label}</b></div>
            <div class="nxs-bar"><i class="hap" style="width:{hStrengthBar}%"></i></div>
          </div>
        </div>

        <button
          type="button"
          class="nxs-test-btn"
          class:busy={nx.sensationsTesting !== ''}
          onclick={() => void testCombinedSensations()}
        >
          <span class="nxs-btn-ico">{@html I('spark')}</span>
          <span>{nx.sensationsTesting ? 'Probando...' : 'Probar en mando'}</span>
        </button>
      </div>

      <!-- Barra de nivel (Nivel 1 Sencillo vs Nivel 2 Avanzado) -->
      <div class="nxs-nav">
        <div class="nxs-tabs" role="tablist">
          <button
            type="button"
            role="tab"
            class="chip"
            class:on={nx.sensationsLevel === 'simple'}
            aria-selected={nx.sensationsLevel === 'simple'}
            onclick={() => setSensationsLevel('simple')}
          >
            Sencillo (1 toque)
          </button>
          <button
            type="button"
            role="tab"
            class="chip"
            class:on={nx.sensationsLevel === 'advanced'}
            aria-selected={nx.sensationsLevel === 'advanced'}
            onclick={() => setSensationsLevel('advanced')}
          >
            Modo avanzado
          </button>
        </div>

        {#if nx.sensationsLevel === 'advanced'}
          <div class="nxs-subtabs" role="tablist">
            <button type="button" role="tab" class="nxs-subtab" class:on={nx.sensationsTab === 'triggers'} onclick={() => setSensationsAdvTab('triggers')}>
              Gatillos (L2/R2)
            </button>
            <button type="button" role="tab" class="nxs-subtab" class:on={nx.sensationsTab === 'haptics'} onclick={() => setSensationsAdvTab('haptics')}>
              Audio Haptics y Audio
            </button>
            <button type="button" role="tab" class="nxs-subtab" class:on={nx.sensationsTab === 'tests'} onclick={() => setSensationsAdvTab('tests')}>
              Pruebas separadas
            </button>
          </div>
        {:else if tl.isDualSenseEdge}
          <span class="nxs-edge-note">DualSense Edge: pon los topes traseros en recorrido largo para sentir el efecto completo.</span>
        {/if}
      </div>

      <!-- Contenido principal -->
      <div class="nxs-body">
        {#if nx.sensationsLevel === 'simple'}
          <!-- NIVEL 1: 6 perfiles combinados en rejilla 3x2 -->
          <div class="nxs-profiles">
            {#each SENSATION_PROFILES as p, i (p.id)}
              {@const active = activeProfileId === p.id}
              {@const focused = nx.sensationsSimpleZone === 'profiles' && nx.sensationsProfileIdx === i}
              <button
                type="button"
                class="glass-in nxs-pcard"
                class:on={active}
                class:f={focused}
                onmouseenter={() => { nx.sensationsSimpleZone = 'profiles'; nx.sensationsProfileIdx = i; }}
                onclick={() => void applySensationProfile(p.id)}
              >
                <span class="nxs-pico">{@html I(p.icon)}</span>
                <span class="nxs-ptxt">
                  <b>{p.label}</b>
                  <small>{p.sub}</small>
                </span>
                {#if active}
                  <span class="nxs-pbadge">Activo</span>
                {/if}
              </button>
            {/each}
          </div>

          <!-- Selector rápido de intensidad háptica -->
          <div class="glass-in nxs-int-row" class:f={nx.sensationsSimpleZone === 'intensity'}>
            <div class="nxs-int-head">
              <b>Intensidad de la háptica HD</b>
              <small>Ajusta la fuerza de Audio Haptics en las empuñaduras sin entrar en porcentajes.</small>
            </div>
            <div class="nxs-int-pills">
              {#each HAPTIC_INTENSITY_STEPS as step, i (step.id)}
                {@const active = activeIntensityId === step.id}
                {@const focused = nx.sensationsSimpleZone === 'intensity' && nx.sensationsIntensityIdx === i}
                <button
                  type="button"
                  class="nxs-pill"
                  class:on={active}
                  class:f={focused}
                  onmouseenter={() => { nx.sensationsSimpleZone = 'intensity'; nx.sensationsIntensityIdx = i; }}
                  onclick={() => void setHapticIntensity(step.id)}
                >
                  {step.label}
                </button>
              {/each}
            </div>
          </div>

        {:else if nx.sensationsTab === 'triggers'}
          <!-- NIVEL 2 · GATILLOS -->
          <div class="nxs-adv-grid">
            <div class="nxs-adv-col">
              <div class="nxs-sec-bar">
                <strong>Presets técnicos (8)</strong>
                <button type="button" class="nxs-btn sm" class:on={tl.linked} onclick={() => void saveTriggerLab({ ...tl, linked: !tl.linked })}>
                  {tl.linked ? 'Enlazados (L2 = R2)' : 'Independientes (L2 ≠ R2)'}
                </button>
              </div>
              <div class="nxs-tpresets">
                {#each TRIGGER_PRESETS as p (p.id)}
                  <button type="button" class="glass-in nxs-tp" class:on={tl.presetId === p.id} onclick={() => void applyTriggerPreset(p.id)}>
                    <b>{p.label}</b>
                    <small>{p.sub}</small>
                  </button>
                {/each}
              </div>
            </div>

            <div class="nxs-adv-col">
              <div class="nxs-sec-bar">
                <strong>Ajuste fino L2 / R2</strong>
                <button type="button" class="nxs-btn sm acc" onclick={() => void testTriggerLab(6000)}>Probar gatillos (6 s)</button>
              </div>
              <div class="nxs-sides">
                {#each (tl.linked ? (['left'] as const) : (['left', 'right'] as const)) as side}
                  {@const s = tl[side]}
                  <div class="glass-in nxs-side">
                    <div class="nxs-side-head">
                      <b>{tl.linked ? 'Gatillos L2 y R2' : side === 'left' ? 'Gatillo izquierdo (L2)' : 'Gatillo derecho (R2)'}</b>
                      <div class="nxs-modes">
                        {#each [['Feedback', 'Resistencia'], ['Weapon', 'Clic arma'], ['Vibration', 'Vibración']] as [id, lbl]}
                          <button type="button" class="nxs-btn xs" class:on={s.mode === id} onclick={() => setTriggerSide(side, { mode: id })}>{lbl}</button>
                        {/each}
                      </div>
                    </div>
                    <div class="nxs-sliders">
                      <label class="nxs-sl">
                        <span>Inicio <b>{s.startPercent}%</b></span>
                        <input type="range" min="0" max="90" step="5" value={s.startPercent} oninput={(e) => setTriggerSide(side, { startPercent: Number((e.target as HTMLInputElement).value) })} />
                      </label>
                      <label class="nxs-sl">
                        <span>Tope / Ritmo <b>{s.wallPercent}%</b></span>
                        <input type="range" min="10" max="100" step="5" value={s.wallPercent} oninput={(e) => setTriggerSide(side, { wallPercent: Number((e.target as HTMLInputElement).value) })} />
                      </label>
                      <label class="nxs-sl">
                        <span>Fuerza <b>{s.forcePercent}%</b></span>
                        <input type="range" min="0" max="100" step="5" value={s.forcePercent} oninput={(e) => setTriggerSide(side, { forcePercent: Number((e.target as HTMLInputElement).value) })} />
                      </label>
                    </div>
                  </div>
                {/each}
              </div>
            </div>
          </div>

        {:else if nx.sensationsTab === 'haptics'}
          <!-- NIVEL 2 · AUDIO HAPTICS Y AUDIO -->
          <div class="nxs-hap-grid">
            <div class="glass-in nxs-box">
              <div class="nxs-sec-bar">
                <div>
                  <strong>Audio Haptics HD (USB y Bluetooth)</strong>
                  <small class="nxs-sub">{ah.runtimeMessage || (ah.enabled ? 'Activo en vivo' : 'Desactivado')}</small>
                </div>
                <div class="nxs-row-btns">
                  <button type="button" class="nxs-btn sm" onclick={() => void testAudioHaptics()}>Probar 3 s</button>
                  <button type="button" class="nxs-btn sm" class:acc={ah.enabled} onclick={() => void saveAudioHaptics({ ...ah, enabled: !ah.enabled })}>
                    {ah.enabled ? 'Activo' : 'Desactivado'}
                  </button>
                </div>
              </div>

              <label class="nxs-sl">
                <span>Ganancia total <b>{ah.gainPercent}%</b></span>
                <input type="range" min="0" max="200" step="5" value={ah.gainPercent} oninput={(e) => void saveAudioHaptics({ ...ah, gainPercent: Number((e.target as HTMLInputElement).value) })} />
              </label>

              <div class="nxs-two-sl">
                <label class="nxs-sl">
                  <span>Empuñadura izquierda <b>{ah.leftStrengthPercent}%</b></span>
                  <input type="range" min="0" max="100" step="5" value={ah.leftStrengthPercent} oninput={(e) => void saveAudioHaptics({ ...ah, leftStrengthPercent: Number((e.target as HTMLInputElement).value) })} />
                </label>
                <label class="nxs-sl">
                  <span>Empuñadura derecha <b>{ah.rightStrengthPercent}%</b></span>
                  <input type="range" min="0" max="100" step="5" value={ah.rightStrengthPercent} oninput={(e) => void saveAudioHaptics({ ...ah, rightStrengthPercent: Number((e.target as HTMLInputElement).value) })} />
                </label>
              </div>
            </div>

            <div class="glass-in nxs-box">
              <div class="nxs-opt-row">
                <span>Fuente de audio</span>
                <div class="nxs-row-btns">
                  <button type="button" class="nxs-btn sm" class:on={ah.source === 'SystemAudio'} onclick={() => void saveAudioHaptics({ ...ah, source: 'SystemAudio', processId: 0 })}>Sistema</button>
                  <button type="button" class="nxs-btn sm" class:on={ah.source === 'AppSession'} onclick={() => void saveAudioHaptics({ ...ah, source: 'AppSession' })}>App / Juego</button>
                </div>
              </div>

              <div class="nxs-opt-row">
                <span>Modo de mezcla</span>
                <div class="nxs-row-btns">
                  <button type="button" class="nxs-btn sm" class:on={ah.mode === 'Mix'} onclick={() => void saveAudioHaptics({ ...ah, mode: 'Mix' })}>Mix (con rumble)</button>
                  <button type="button" class="nxs-btn sm" class:on={ah.mode === 'Replace'} onclick={() => void saveAudioHaptics({ ...ah, mode: 'Replace' })}>Replace (solo audio)</button>
                </div>
              </div>

              <div class="nxs-opt-row">
                <span>Enfoque en graves</span>
                <div class="nxs-row-btns">
                  {#each [['Low', 'Suave'], ['Balanced', 'Equilibrado'], ['Deep', 'Profundo']] as [id, lbl]}
                    <button type="button" class="nxs-btn sm" class:on={ah.bassFocus === id} onclick={() => void saveAudioHaptics({ ...ah, bassFocus: id })}>{lbl}</button>
                  {/each}
                </div>
              </div>

              <div class="nxs-opt-row">
                <span>Altavoz y auriculares AUX</span>
                <div class="nxs-row-btns">
                  <button type="button" class="nxs-btn sm" class:on={ah.streamToSpeaker} onclick={() => void saveAudioHaptics({ ...ah, streamToSpeaker: !ah.streamToSpeaker })}>
                    {ah.streamToSpeaker ? 'Audio al mando: Sí' : 'Audio al mando: No'}
                  </button>
                  <button type="button" class="nxs-btn sm" class:on={ah.headsetOnly} onclick={() => void saveAudioHaptics({ ...ah, headsetOnly: !ah.headsetOnly })}>
                    {ah.headsetOnly ? 'Solo auriculares' : 'Altavoz + AUX'}
                  </button>
                </div>
              </div>
            </div>
          </div>

        {:else}
          <!-- NIVEL 2 · PRUEBAS SEPARADAS -->
          <div class="nxs-tests-grid">
            <button type="button" class="glass-in nxs-tcard" class:busy={nx.sensationsTesting === 'triggers'} onclick={() => void testTriggerLab(6000)}>
              <span class="nxs-pico">{@html I('sliders')}</span>
              <b>Gatillos adaptativos (6 s)</b>
              <small>Aplica el efecto actual en L2 y R2 durante 6 segundos para comprobar la resistencia física.</small>
              <span class="nxs-tgo">Probar ahora</span>
            </button>

            <button type="button" class="glass-in nxs-tcard" class:busy={nx.sensationsTesting === 'haptics'} onclick={() => void testAudioHaptics()}>
              <span class="nxs-pico">{@html I('spark')}</span>
              <b>Audio Haptics HD (3 s)</b>
              <small>Barrido háptico por empuñadura izquierda, derecha y ambas (USB 4 canales o Bluetooth Opus).</small>
              <span class="nxs-tgo">Probar ahora</span>
            </button>

            <button type="button" class="glass-in nxs-tcard" class:busy={nx.sensationsTesting === 'rumble'} onclick={() => void testGripRumble()}>
              <span class="nxs-pico">{@html I('pad')}</span>
              <b>Vibración HID empuñaduras (3 s)</b>
              <small>Prueba directa de los motores izquierdo, derecho y ambos sin depender de audio ni de juego.</small>
              <span class="nxs-tgo">Probar ahora</span>
            </button>
          </div>

          <div class="glass-in nxs-quick-rumble">
            <div>
              <b>Pulsos rápidos de vibración</b>
              <small>Comprueba al instante la respuesta del motor pesado (izquierdo) y agudo (derecho).</small>
            </div>
            <div class="nxs-row-btns">
              <button type="button" class="nxs-btn sm" onclick={() => void fireQuickRumble(70, 90, 220)}>Suave</button>
              <button type="button" class="nxs-btn sm" onclick={() => void fireQuickRumble(150, 140, 350)}>Medio</button>
              <button type="button" class="nxs-btn sm" onclick={() => void fireQuickRumble(250, 220, 550)}>Fuerte</button>
              <button type="button" class="nxs-btn sm" onclick={() => void fireQuickRumble(220, 0, 600)}>Solo pesado</button>
              <button type="button" class="nxs-btn sm" onclick={() => void fireQuickRumble(0, 220, 600)}>Solo agudo</button>
              <button type="button" class="nxs-btn sm danger" onclick={() => void fireQuickRumble(0, 0, 50)}>Parar</button>
            </div>
          </div>
        {/if}
      </div>
    </div>
  </div>

  <Hints list={hints} />
</div>

<style>
  .nxs-scrim { z-index: 32; }
  .nxs-win {
    position: absolute; left: 24px; top: 24px; width: 1232px; height: 620px;
    --r: var(--r-l); cursor: default;
  }
  .nxs-face {
    position: relative; height: 100%; padding: var(--s-5);
    display: flex; flex-direction: column; gap: var(--s-3);
    background: var(--face-hi); color: var(--ink);
  }

  .nxs-head { display: flex; align-items: center; justify-content: space-between; gap: var(--s-4); flex: none; }
  .nxs-title { display: flex; align-items: center; gap: var(--s-3); }
  .nxs-ico {
    width: 46px; height: 46px; border-radius: var(--r-m); background: var(--gv); color: var(--on);
    display: grid; place-items: center; flex: none;
    box-shadow: inset 0 1.5px 0 rgba(255, 255, 255, .45);
  }
  .nxs-ico :global(svg) { width: var(--i-l); height: var(--i-l); filter: drop-shadow(0 1px 1.5px rgba(0, 0, 0, .28)); }
  .nxs-title h2 { margin: 0; font: 800 var(--t-2xl)/1.15 var(--round); color: var(--ink); }
  .nxs-title p { margin: 2px 0 0; font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); }
  .nxs-badges { display: flex; align-items: center; gap: var(--s-2); flex: none; }

  .nxs-tag {
    display: inline-flex; align-items: center; gap: var(--s-1); height: 26px; padding: 0 var(--s-3);
    border-radius: var(--r-pill); font: 800 var(--t-xs)/1 var(--round); letter-spacing: .04em; text-transform: uppercase;
    background: var(--glass-chip); color: var(--ink-2); box-shadow: inset 0 0 0 1px var(--line); white-space: nowrap;
  }
  .nxs-tag.ok { background: color-mix(in srgb, var(--ok) 18%, var(--tint-base)); color: var(--ok-f); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--ok) 45%, transparent); }
  :global(#stage[data-theme="dark"]) .nxs-tag.ok { color: color-mix(in srgb, var(--ok) 65%, white); }
  .nxs-tag.warn { background: color-mix(in srgb, var(--warn) 24%, var(--tint-base)); color: var(--amk); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--warn) 55%, transparent); }
  .nxs-tag.acc { background: color-mix(in srgb, var(--f1) 14%, var(--tint-base)); color: var(--f1); }
  :global(#stage[data-theme="dark"]) .nxs-tag.acc { color: var(--g1); }

  /* Hero */
  .nxs-hero {
    flex: none; padding: var(--s-3) var(--s-5);
    display: grid; grid-template-columns: 1.15fr 1.25fr auto; align-items: center; gap: var(--s-5);
  }
  .nxs-hero-info { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .nxs-hero-lbl { font: 800 var(--t-xs)/1 var(--round); text-transform: uppercase; letter-spacing: .06em; color: var(--ink-2); }
  .nxs-hero-info strong { font: 800 var(--t-xl)/1.15 var(--round); color: var(--ink); }
  .nxs-hero-info small { font: 500 var(--t-s)/1.25 var(--round); color: var(--ink-2); }

  .nxs-meters { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: var(--s-3); }
  .nxs-meter { display: flex; flex-direction: column; gap: 5px; }
  .nxs-mhead { display: flex; justify-content: space-between; gap: 6px; font: 700 var(--t-xs)/1 var(--round); color: var(--ink-2); }
  .nxs-mhead b { color: var(--ink); font-weight: 800; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .nxs-bar { height: 7px; border-radius: var(--r-pill); background: var(--glass-chip); box-shadow: inset 0 0 0 1px var(--line); overflow: hidden; }
  .nxs-bar i { display: block; height: 100%; border-radius: var(--r-pill); background: var(--gv); transition: width var(--d-2) var(--e-soft); }
  .nxs-bar i.hap { background: linear-gradient(90deg, var(--f1), var(--g1)); }

  .nxs-test-btn {
    display: inline-flex; align-items: center; gap: var(--s-2); height: 40px; padding: 0 var(--s-4);
    border: none; border-radius: var(--r-pill); background: var(--gv); color: var(--on);
    font: 800 var(--t-s)/1 var(--round); cursor: pointer; white-space: nowrap;
    box-shadow: inset 0 1.5px 0 rgba(255, 255, 255, .4), 0 4px 12px color-mix(in srgb, var(--f1) 28%, transparent);
    transition: transform .1s var(--e-soft), filter .15s;
  }
  .nxs-test-btn:hover { filter: brightness(1.06); }
  .nxs-test-btn:active { transform: scale(.97); }
  .nxs-test-btn.busy { filter: brightness(1.12); }
  .nxs-btn-ico { width: 16px; height: 16px; display: grid; place-items: center; }
  .nxs-btn-ico :global(svg) { width: 16px; height: 16px; }

  /* Navegación de nivel y subpestañas */
  .nxs-nav { display: flex; align-items: center; justify-content: space-between; gap: var(--s-3); flex: none; }
  .nxs-tabs { display: flex; gap: var(--s-2); }
  .nxs-subtabs { display: flex; gap: 6px; padding: 3px; border-radius: var(--r-pill); background: var(--glass-chip); box-shadow: inset 0 0 0 1px var(--line); }
  .nxs-subtab {
    border: none; background: transparent; color: var(--ink-2); padding: 6px 14px; border-radius: var(--r-pill);
    font: 700 var(--t-s)/1 var(--round); cursor: pointer; transition: background var(--d-2) var(--e-soft), color var(--d-2) var(--e-soft);
  }
  .nxs-subtab.on { background: var(--f1); color: var(--on); }
  .nxs-edge-note { font: 600 var(--t-xs)/1.2 var(--round); color: var(--amk); }

  .nxs-body { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: var(--s-3); overflow-y: auto; }

  /* Nivel 1 · Perfiles 3x2 */
  .nxs-profiles { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: var(--s-3); flex: 1; }
  .nxs-pcard {
    position: relative; border: none; padding: var(--s-4); text-align: left; cursor: pointer;
    display: flex; align-items: center; gap: var(--s-3); color: var(--ink);
    transition: transform .12s var(--e-soft), box-shadow .15s, background .15s;
  }
  .nxs-pcard:hover { background: var(--panel); }
  .nxs-pcard.on {
    background: color-mix(in srgb, var(--f1) 14%, var(--glass-in));
    box-shadow: inset 0 0 0 2px var(--f1);
  }
  .nxs-pcard.f {
    box-shadow: 0 0 0 3px var(--f1), inset 0 0 0 1px var(--line-2);
    transform: translateY(-1px);
  }
  .nxs-pico {
    width: 40px; height: 40px; border-radius: var(--r-m); flex: none;
    display: grid; place-items: center; background: var(--glass-chip); color: var(--f1);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .nxs-pcard.on .nxs-pico { background: var(--gv); color: var(--on); box-shadow: none; }
  .nxs-pico :global(svg) { width: 20px; height: 20px; }
  .nxs-ptxt { display: flex; flex-direction: column; gap: 3px; min-width: 0; }
  .nxs-ptxt b { font: 800 var(--t-l)/1.15 var(--round); color: var(--ink); }
  .nxs-ptxt small { font: 500 var(--t-s)/1.3 var(--round); color: var(--ink-2); }
  .nxs-pbadge {
    position: absolute; top: 10px; right: 12px;
    padding: 3px 8px; border-radius: var(--r-pill); background: var(--f1); color: var(--on);
    font: 800 10px/1 var(--round); letter-spacing: .04em; text-transform: uppercase;
  }

  /* Nivel 1 · Intensidad háptica */
  .nxs-int-row {
    flex: none; padding: var(--s-3) var(--s-4);
    display: flex; align-items: center; justify-content: space-between; gap: var(--s-4);
  }
  .nxs-int-row.f { box-shadow: 0 0 0 2px var(--f1), inset 0 0 0 1px var(--line-2); }
  .nxs-int-head { display: flex; flex-direction: column; gap: 2px; }
  .nxs-int-head b { font: 800 var(--t-m)/1.15 var(--round); color: var(--ink); }
  .nxs-int-head small { font: 500 var(--t-xs)/1.3 var(--round); color: var(--ink-2); }
  .nxs-int-pills { display: flex; gap: 8px; flex: none; }
  .nxs-pill {
    min-width: 96px; height: 36px; padding: 0 var(--s-3); border: none; border-radius: var(--r-pill);
    background: var(--glass-chip); color: var(--ink-2); font: 800 var(--t-s)/1 var(--round);
    box-shadow: inset 0 0 0 1px var(--line); cursor: pointer; transition: all .14s var(--e-soft);
  }
  .nxs-pill.on { background: var(--gv); color: var(--on); box-shadow: none; }
  .nxs-pill.f { box-shadow: 0 0 0 2.5px var(--f1); }

  /* Nivel 2 · Avanzado */
  .nxs-adv-grid { display: grid; grid-template-columns: 1.05fr 1fr; gap: var(--s-4); flex: 1; min-height: 0; }
  .nxs-adv-col { display: flex; flex-direction: column; gap: var(--s-2); min-height: 0; }
  .nxs-sec-bar { display: flex; align-items: center; justify-content: space-between; gap: var(--s-2); flex: none; }
  .nxs-sec-bar strong { font: 800 var(--t-m)/1.2 var(--round); color: var(--ink); }
  .nxs-sub { display: block; font: 500 var(--t-xs)/1.3 var(--round); color: var(--ink-2); margin-top: 2px; }

  .nxs-tpresets { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; }
  .nxs-tp {
    border: none; padding: 10px 12px; text-align: left; cursor: pointer;
    display: flex; flex-direction: column; gap: 2px; color: var(--ink);
  }
  .nxs-tp b { font: 800 var(--t-s)/1.2 var(--round); }
  .nxs-tp small { font: 500 var(--t-xs)/1.25 var(--round); color: var(--ink-2); }
  .nxs-tp.on { background: color-mix(in srgb, var(--f1) 16%, var(--glass-in)); box-shadow: inset 0 0 0 2px var(--f1); }

  .nxs-sides { display: flex; flex-direction: column; gap: var(--s-2); }
  .nxs-side { padding: 12px 14px; display: flex; flex-direction: column; gap: 8px; }
  .nxs-side-head { display: flex; align-items: center; justify-content: space-between; gap: 8px; flex-wrap: wrap; }
  .nxs-side-head b { font: 800 var(--t-s)/1.1 var(--round); }
  .nxs-modes { display: flex; gap: 6px; }
  .nxs-sliders { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; }

  .nxs-sl { display: flex; flex-direction: column; gap: 4px; font: 600 var(--t-xs)/1.1 var(--round); color: var(--ink-2); }
  .nxs-sl span { display: flex; justify-content: space-between; }
  .nxs-sl b { color: var(--ink); font-weight: 800; }
  .nxs-sl input { width: 100%; accent-color: var(--f1); cursor: pointer; }

  .nxs-hap-grid { display: grid; grid-template-columns: 1fr 1fr; gap: var(--s-3); flex: 1; }
  .nxs-box { padding: var(--s-4); display: flex; flex-direction: column; gap: var(--s-3); justify-content: space-between; }
  .nxs-two-sl { display: grid; grid-template-columns: 1fr 1fr; gap: var(--s-3); }
  .nxs-opt-row { display: flex; align-items: center; justify-content: space-between; gap: var(--s-2); font: 700 var(--t-s)/1.2 var(--round); color: var(--ink); }
  .nxs-row-btns { display: flex; flex-wrap: wrap; gap: 6px; }

  .nxs-tests-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: var(--s-3); flex: 1; }
  .nxs-tcard {
    border: none; padding: var(--s-4); text-align: left; cursor: pointer;
    display: flex; flex-direction: column; gap: 8px; color: var(--ink);
  }
  .nxs-tcard b { font: 800 var(--t-l)/1.2 var(--round); }
  .nxs-tcard small { font: 500 var(--t-s)/1.35 var(--round); color: var(--ink-2); flex: 1; }
  .nxs-tcard.busy { box-shadow: inset 0 0 0 2px var(--f1); }
  .nxs-tgo {
    align-self: flex-start; padding: 6px 12px; border-radius: var(--r-pill);
    background: var(--gv); color: var(--on); font: 800 var(--t-xs)/1 var(--round);
  }

  .nxs-quick-rumble {
    flex: none; padding: var(--s-3) var(--s-4);
    display: flex; align-items: center; justify-content: space-between; gap: var(--s-3);
  }
  .nxs-quick-rumble b { display: block; font: 800 var(--t-m)/1.2 var(--round); }
  .nxs-quick-rumble small { display: block; font: 500 var(--t-xs)/1.3 var(--round); color: var(--ink-2); }

  .nxs-btn {
    border: none; border-radius: var(--r-pill); background: var(--glass-chip); color: var(--ink);
    box-shadow: inset 0 0 0 1px var(--line); font: 700 var(--t-xs)/1 var(--round); cursor: pointer;
    padding: 8px 13px; transition: background .14s, color .14s;
  }
  .nxs-btn.sm { padding: 7px 12px; }
  .nxs-btn.xs { padding: 5px 10px; font-size: 11px; }
  .nxs-btn.on, .nxs-btn.acc { background: var(--f1); color: var(--on); box-shadow: none; }
  .nxs-btn.danger { color: var(--bad-f); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--bad) 45%, transparent); }
  :global(#stage[data-theme="dark"]) .nxs-btn.danger { color: color-mix(in srgb, var(--bad) 80%, white); }
</style>
