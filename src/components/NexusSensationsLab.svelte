<script lang="ts">
  // Sensaciones del mando: gatillos adaptativos L2/R2, Audio Haptics HD y vibración (Mesa unificada P-39 #1).
  import { ic, SET_ICON } from '../lib/icons';
  import NexusHapticsMonitor from './NexusHapticsMonitor.svelte';
  import {
    HAPTIC_INTENSITY_STEPS,
    SENSATION_PROFILES,
    TRIGGER_PRESET_LABEL,
    applySensationProfile,
    applyTriggerPreset,
    detectHapticIntensity,
    detectSensationProfile,
    fireQuickRumble,
    nx,
    resetSensations,
    saveAudioHaptics,
    saveTriggerLab,
    setHapticIntensity,
    testAudioHaptics,
    testCombinedSensations,
    testGripRumble,
    testTriggerLab,
  } from '../lib/nexus.svelte';

  let { embedded: _embedded = false }: { embedded?: boolean } = $props();

  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.sliders);

  const TRIGGER_PRESETS = [
    { id: 'native', label: 'Nativo del juego' },
    { id: 'off', label: 'Sin efecto' },
    { id: 'rumble', label: 'Automático (Rumble)' },
    { id: 'shooter_precision', label: 'Shooter · Precisión' },
    { id: 'shooter_auto', label: 'Shooter · Automática' },
    { id: 'racing', label: 'Conducción' },
    { id: 'bow', label: 'Arco / Aventura' },
    { id: 'competitive', label: 'Competitivo' },
  ];

  const tl = $derived(nx.triggers);
  const ah = $derived(nx.haptics);
  const activeProfileId = $derived(detectSensationProfile(tl, ah));
  const activeIntensityId = $derived(detectHapticIntensity(ah));
  const activeIntensity = $derived(HAPTIC_INTENSITY_STEPS.find((s) => s.id === activeIntensityId) ?? HAPTIC_INTENSITY_STEPS[0]);
  const triggerLabel = $derived(TRIGGER_PRESET_LABEL[tl.enabled ? tl.presetId : 'native'] ?? 'Personalizado');

  const lForce = $derived(tl.enabled && tl.leftActive ? tl.left.forcePercent : tl.enabled && tl.leftGameRumble ? 45 : 0);
  const rForce = $derived(tl.enabled && tl.rightActive ? tl.right.forcePercent : tl.enabled && tl.rightGameRumble ? 45 : 0);
  const hBar = $derived(ah.enabled ? Math.min(100, Math.round((ah.gainPercent / 150) * 100)) : 0);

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
</script>

<div class="nxm-view">
  <header class="nxm-head">
    <div>
      <h2>Sensaciones</h2>
      <p>Gatillos adaptativos L2/R2, Audio Haptics HD y vibración.</p>
    </div>
    <div class="nxm-chips">
      <button type="button" class="nxm-btn" onclick={() => void resetSensations()}>Por defecto</button>
      <button type="button" class="b-main nxs-cta" onclick={() => void testCombinedSensations()}>
        {nx.sensationsTesting ? 'Probando...' : 'Probar en mando'}
      </button>
    </div>
  </header>

  <!-- Medidores en vivo -->
  <div class="nxm-card nxm-g3">
    <div class="nxm-meter">
      <div class="nxm-field-lbl"><span>Gatillo L2</span><b>{tl.enabled && tl.leftActive ? `${lForce}%` : triggerLabel}</b></div>
      <div class="nxm-meter-bar"><i style="width:{lForce}%"></i></div>
    </div>
    <div class="nxm-meter">
      <div class="nxm-field-lbl"><span>Gatillo R2</span><b>{tl.enabled && tl.rightActive ? `${rForce}%` : triggerLabel}</b></div>
      <div class="nxm-meter-bar"><i style="width:{rForce}%"></i></div>
    </div>
    <div class="nxm-meter">
      <div class="nxm-field-lbl"><span>Háptica HD</span><b>{activeIntensity.label}</b></div>
      <div class="nxm-meter-bar"><i style="width:{hBar}%"></i></div>
    </div>
  </div>

  <!-- Monitor háptico en tiempo real -->
  <NexusHapticsMonitor />

  <!-- 6 perfiles rápidos -->
  <div class="nxm-g3">
    {#each SENSATION_PROFILES as p (p.id)}
      {@const active = activeProfileId === p.id}
      <button type="button" class="nxm-mode-card" class:on={active} onclick={() => void applySensationProfile(p.id)}>
        <div class="nxm-row">
          <b>{p.label}</b>
          {#if active}<span class="nxm-tag acc">Activo</span>{/if}
        </div>
        <small>{p.sub}</small>
      </button>
    {/each}
  </div>

  <!-- Intensidad háptica rápida -->
  <div class="nxm-card">
    <div class="nxm-row">
      <div>
        <strong>Intensidad de la háptica HD</strong>
        <p class="nxm-muted">Ajusta la fuerza en las empuñaduras sin entrar en porcentajes.</p>
      </div>
      <div class="nxm-chips">
        {#each HAPTIC_INTENSITY_STEPS as step (step.id)}
          <button type="button" class="chip" class:on={activeIntensityId === step.id} onclick={() => void setHapticIntensity(step.id)}>
            {step.label}
          </button>
        {/each}
      </div>
    </div>
  </div>

  {#if tl.isDualSenseEdge}
    <div class="nxm-notice warn">
      DualSense Edge: pon los topes traseros en recorrido largo para sentir la resistencia completa en L2 y R2.
    </div>
  {/if}

  <!-- Ajuste avanzado desplegable -->
  <details class="nxm-adv">
    <summary>
      <span>Ajuste avanzado (L2/R2, Audio Haptics y pruebas)</span>
      <span class="nxm-sum-sub">Sliders y pulsos</span>
      <span class="nxm-chev">{@html I('chevR')}</span>
    </summary>
    <div class="nxm-adv-body">
      <div class="nxm-g2">
        <div class="nxm-subbox">
          <div class="nxm-row">
            <strong>Gatillos L2 / R2</strong>
            <button type="button" class="nxm-btn sm" class:on={tl.linked} onclick={() => void saveTriggerLab({ ...tl, linked: !tl.linked })}>
              {tl.linked ? 'Enlazados' : 'Independientes'}
            </button>
          </div>
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>Preset de gatillos</span></span>
            <select class="nxm-select" value={tl.presetId} onchange={(e) => void applyTriggerPreset((e.target as HTMLSelectElement).value)}>
              {#each TRIGGER_PRESETS as tp (tp.id)}
                <option value={tp.id}>{tp.label}</option>
              {/each}
            </select>
          </label>
          {#each (tl.linked ? (['left'] as const) : (['left', 'right'] as const)) as side}
            {@const s = tl[side]}
            <div class="nxs-side">
              <div class="nxm-row">
                <span class="nxm-sec-lbl">{tl.linked ? 'L2 y R2' : side === 'left' ? 'Gatillo L2' : 'Gatillo R2'}</span>
                <div class="nxm-chips">
                  {#each [['Feedback', 'Resistencia'], ['Weapon', 'Clic'], ['Vibration', 'Vibración']] as [id, lbl]}
                    <button type="button" class="nxm-btn sm" class:on={s.mode === id} onclick={() => setTriggerSide(side, { mode: id })}>{lbl}</button>
                  {/each}
                </div>
              </div>
              <label class="nxm-field">
                <span class="nxm-field-lbl"><span>Fuerza</span><b>{s.forcePercent}%</b></span>
                <input type="range" class="nxm-slider" min="0" max="100" step="5" value={s.forcePercent} oninput={(e) => setTriggerSide(side, { forcePercent: Number((e.target as HTMLInputElement).value) })} />
              </label>
              <div class="nxm-g2-tight">
                <label class="nxm-field">
                  <span class="nxm-field-lbl"><span>Inicio</span><b>{s.startPercent}%</b></span>
                  <input type="range" class="nxm-slider" min="0" max="90" step="5" value={s.startPercent} oninput={(e) => setTriggerSide(side, { startPercent: Number((e.target as HTMLInputElement).value) })} />
                </label>
                <label class="nxm-field">
                  <span class="nxm-field-lbl"><span>Tope</span><b>{s.wallPercent}%</b></span>
                  <input type="range" class="nxm-slider" min="10" max="100" step="5" value={s.wallPercent} oninput={(e) => setTriggerSide(side, { wallPercent: Number((e.target as HTMLInputElement).value) })} />
                </label>
              </div>
            </div>
          {/each}
        </div>

        <div class="nxm-subbox">
          <div class="nxm-row">
            <strong>Audio Haptics HD</strong>
            <button type="button" class="nxm-sw" class:on={ah.enabled} aria-label="Alternar Audio Haptics" onclick={() => void saveAudioHaptics({ ...ah, enabled: !ah.enabled })}>
              <i></i>
            </button>
          </div>
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>Ganancia total</span><b>{ah.gainPercent}%</b></span>
            <input type="range" class="nxm-slider" min="0" max="200" step="5" value={ah.gainPercent} oninput={(e) => void saveAudioHaptics({ ...ah, gainPercent: Number((e.target as HTMLInputElement).value) })} />
          </label>
          <div class="nxm-g2-tight">
            <label class="nxm-field">
              <span class="nxm-field-lbl"><span>Empuñadura izq.</span><b>{ah.leftStrengthPercent}%</b></span>
              <input type="range" class="nxm-slider" min="0" max="100" step="5" value={ah.leftStrengthPercent} oninput={(e) => void saveAudioHaptics({ ...ah, leftStrengthPercent: Number((e.target as HTMLInputElement).value) })} />
            </label>
            <label class="nxm-field">
              <span class="nxm-field-lbl"><span>Empuñadura der.</span><b>{ah.rightStrengthPercent}%</b></span>
              <input type="range" class="nxm-slider" min="0" max="100" step="5" value={ah.rightStrengthPercent} oninput={(e) => void saveAudioHaptics({ ...ah, rightStrengthPercent: Number((e.target as HTMLInputElement).value) })} />
            </label>
          </div>
          <div class="nxm-g2-tight">
            <label class="nxm-field">
              <span class="nxm-field-lbl"><span>Fuente de audio</span></span>
              <select class="nxm-select" value={ah.source} onchange={(e) => void saveAudioHaptics({ ...ah, source: (e.target as HTMLSelectElement).value as typeof ah.source, processId: 0 })}>
                <option value="SystemAudio">Sistema</option>
                <option value="AppSession">App o juego</option>
              </select>
            </label>
            <label class="nxm-field">
              <span class="nxm-field-lbl"><span>Perfil táctil HD</span></span>
              <select class="nxm-select" value={ah.bassFocus} onchange={(e) => void saveAudioHaptics({ ...ah, bassFocus: (e.target as HTMLSelectElement).value as typeof ah.bassFocus })}>
                <option value="Balanced">Equilibrado</option>
                <option value="Punchy">Acción / Shooter</option>
                <option value="Wide">Carreras / Texturas</option>
                <option value="Deep">Cinematográfico / Suave</option>
                <option value="Low">Suave (clásico)</option>
              </select>
            </label>
          </div>
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>Vibración normal del juego</span></span>
            <select class="nxm-select" value={ah.mode} onchange={(e) => void saveAudioHaptics({ ...ah, mode: (e.target as HTMLSelectElement).value as typeof ah.mode })}>
              <option value="Mix">Mezcla (Rumble del juego + Audio-a-Háptica)</option>
              <option value="Replace">Solo Audio-a-Háptica</option>
            </select>
          </label>
          <div class="nxm-set-row">
            <div class="nxm-set-txt">
              <b>Audio al altavoz / AUX del mando</b>
              <small>Activa el envío de sonido al DualSense</small>
            </div>
            <button type="button" class="nxm-sw" class:on={ah.streamToSpeaker} aria-label="Audio al mando" onclick={() => void saveAudioHaptics({ ...ah, streamToSpeaker: !ah.streamToSpeaker })}>
              <i></i>
            </button>
          </div>
        </div>
      </div>

      <div class="nxm-chips nxs-pulses">
        <button type="button" class="nxm-btn sm" onclick={() => void testTriggerLab(6000)}>Probar gatillos (6 s)</button>
        <button type="button" class="nxm-btn sm" onclick={() => void testAudioHaptics()}>Probar háptica (3 s)</button>
        <button type="button" class="nxm-btn sm" onclick={() => void testGripRumble()}>Vibración HID (3 s)</button>
        <button type="button" class="nxm-btn sm" onclick={() => void fireQuickRumble(70, 90, 220)}>Suave</button>
        <button type="button" class="nxm-btn sm" onclick={() => void fireQuickRumble(150, 140, 350)}>Medio</button>
        <button type="button" class="nxm-btn sm" onclick={() => void fireQuickRumble(250, 220, 550)}>Fuerte</button>
        <button type="button" class="nxm-btn sm danger" onclick={() => void fireQuickRumble(0, 0, 50)}>Parar</button>
      </div>
    </div>
  </details>
</div>

<style>
  .nxs-cta { height: 40px; font-size: var(--t-m); }
  .nxs-side {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    padding-top: var(--s-2);
    border-top: 1px solid var(--line);
  }
  .nxs-pulses {
    padding-top: var(--s-3);
    border-top: 1px solid var(--line);
  }
</style>
