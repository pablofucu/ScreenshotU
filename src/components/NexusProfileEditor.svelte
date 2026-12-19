<script lang="ts">
  // Editor completo de perfiles Nexus:
  // MDM-10 (Grupo 8): Mapa visual SVG, remapeo, Shift Modifiers, Macros y Acciones Especiales.
  // MDM-11 (Grupo 9): Sticks, Curvas Bézier SVG, Flick Stick, Gatillos, Touchpad, Giroscopio y Vibración.
  import { onDestroy, onMount } from 'svelte';
  import {
    clearControlMapping,
    closeProfileEditor,
    deleteSpecialAction,
    nx,
    refreshProfileEditor,
    saveControlMapping,
    saveProfileTuning,
    saveSpecialAction,
  } from '../lib/nexus.svelte';
  import {
    isTauriRuntime,
    nexusProfileEditorLiveInput,
    type NexusControlMapping,
    type NexusProfileTuning,
    type NexusSpecialAction,
    type NexusStickTuning,
    type NexusTriggerTuning,
  } from '../lib/nexus';
  import BezierCurveEditor from './BezierCurveEditor.svelte';

  type PadModel = 'dualsense' | 'edge' | 'ds4' | 'switch_pro' | 'joycon';

  const MODELS: Array<{ id: PadModel; label: string }> = [
    { id: 'dualsense', label: 'DualSense' },
    { id: 'edge', label: 'DualSense Edge' },
    { id: 'ds4', label: 'DualShock 4' },
    { id: 'switch_pro', label: 'Switch Pro' },
    { id: 'joycon', label: 'Joy-Con' },
  ];

  const TABS: Array<{ id: typeof nx.editorTab; label: string }> = [
    { id: 'map', label: 'Mapa y Remapeo' },
    { id: 'shift', label: 'Shift' },
    { id: 'macros', label: 'Macros' },
    { id: 'special', label: 'Acciones' },
    { id: 'sticks', label: 'Sticks y Bézier' },
    { id: 'triggers', label: 'Gatillos' },
    { id: 'touchpad', label: 'Touchpad' },
    { id: 'gyro', label: 'Giroscopio' },
    { id: 'advanced', label: 'Vibración' },
  ];

  interface PadHotspot {
    id: string;
    label: string;
    x: number;
    y: number;
    models?: PadModel[];
  }

  const HOTSPOTS: PadHotspot[] = [
    { id: 'L2', label: 'L2', x: 95, y: 26 },
    { id: 'L1', label: 'L1', x: 95, y: 54 },
    { id: 'R2', label: 'R2', x: 325, y: 26 },
    { id: 'R1', label: 'R1', x: 325, y: 54 },
    { id: 'Share', label: 'Create', x: 140, y: 80 },
    { id: 'Options', label: 'Options', x: 280, y: 80 },
    { id: 'TouchLeft', label: 'Touch Izq', x: 184, y: 86, models: ['dualsense', 'edge', 'ds4'] },
    { id: 'TouchRight', label: 'Touch Der', x: 236, y: 86, models: ['dualsense', 'edge', 'ds4'] },
    { id: 'DpadUp', label: 'Arriba', x: 98, y: 108 },
    { id: 'DpadLeft', label: 'Izq', x: 74, y: 132 },
    { id: 'DpadRight', label: 'Der', x: 122, y: 132 },
    { id: 'DpadDown', label: 'Abajo', x: 98, y: 156 },
    { id: 'Triangle', label: 'Triáng.', x: 322, y: 106 },
    { id: 'Square', label: 'Cuadr.', x: 296, y: 132 },
    { id: 'Circle', label: 'Círc.', x: 348, y: 132 },
    { id: 'Cross', label: 'Cruz', x: 322, y: 158 },
    { id: 'L3', label: 'L3', x: 154, y: 176 },
    { id: 'R3', label: 'R3', x: 266, y: 176 },
    { id: 'PS', label: 'PS', x: 210, y: 154 },
    { id: 'Mute', label: 'Mute', x: 210, y: 184, models: ['dualsense', 'edge'] },
    { id: 'FnL', label: 'FnL', x: 154, y: 214, models: ['edge'] },
    { id: 'FnR', label: 'FnR', x: 266, y: 214, models: ['edge'] },
    { id: 'BLP', label: 'Palanca I', x: 104, y: 214, models: ['edge'] },
    { id: 'BRP', label: 'Palanca D', x: 316, y: 214, models: ['edge'] },
    { id: 'Capture', label: 'Captura', x: 176, y: 124, models: ['switch_pro', 'joycon'] },
    { id: 'Switch2C', label: 'Botón C', x: 244, y: 124, models: ['switch_pro', 'joycon'] },
  ];

  const X360_OUTPUTS = [
    'A', 'B', 'X', 'Y', 'LB', 'RB', 'LT', 'RT', 'LS', 'RS', 'Back', 'Start', 'Guide',
    'DpadUp', 'DpadDown', 'DpadLeft', 'DpadRight',
    'LXNeg', 'LXPos', 'LYNeg', 'LYPos', 'RXNeg', 'RXPos', 'RYNeg', 'RYPos',
    'TouchpadClick', 'LeftMouse', 'RightMouse', 'MiddleMouse', 'FourthMouse', 'FifthMouse',
    'WUP', 'WDOWN', 'WLEFT', 'WRIGHT', 'Unbound',
  ];

  const COMMON_KEYS: Array<{ label: string; vk: number }> = [
    { label: 'Espacio', vk: 32 }, { label: 'Intro', vk: 13 }, { label: 'Esc', vk: 27 },
    { label: 'Tab', vk: 9 }, { label: 'Shift Izq', vk: 160 }, { label: 'Ctrl Izq', vk: 162 },
    { label: 'Alt Izq', vk: 164 }, { label: 'W', vk: 87 }, { label: 'A', vk: 65 },
    { label: 'S', vk: 83 }, { label: 'D', vk: 68 }, { label: 'E', vk: 69 },
    { label: 'F', vk: 70 }, { label: 'R', vk: 82 }, { label: 'Q', vk: 81 },
    { label: 'F12 (Captura)', vk: 123 }, { label: 'ImprPant', vk: 44 },
  ];

  // Shift triggers matching DS4Windows ShiftTrigger indices (1-based)
  const SHIFT_TRIGGERS: Array<{ id: number; label: string }> = [
    { id: 0, label: 'Ninguno' },
    { id: 1, label: 'Cross / A' }, { id: 2, label: 'Circle / B' }, { id: 3, label: 'Square / X' }, { id: 4, label: 'Triangle / Y' },
    { id: 5, label: 'Options' }, { id: 6, label: 'Share / Create' },
    { id: 7, label: 'D-Pad Arriba' }, { id: 8, label: 'D-Pad Abajo' }, { id: 9, label: 'D-Pad Izq' }, { id: 10, label: 'D-Pad Der' },
    { id: 11, label: 'PS / Home' }, { id: 12, label: 'L1' }, { id: 13, label: 'R1' }, { id: 14, label: 'L2' }, { id: 15, label: 'R2' },
    { id: 16, label: 'L3' }, { id: 17, label: 'R3' },
    { id: 18, label: 'Touch Izq' }, { id: 19, label: 'Touch Sup' }, { id: 20, label: 'Touch Multi' }, { id: 21, label: 'Touch Der' },
    { id: 22, label: 'Mute (DualSense)' }, { id: 23, label: 'FnL (Edge)' }, { id: 24, label: 'FnR (Edge)' },
    { id: 25, label: 'Palanca Izq (BLP)' }, { id: 26, label: 'Palanca Der (BRP)' },
    { id: 27, label: 'Switch 2 C' }, { id: 28, label: 'Switch 2 IR Izq' }, { id: 29, label: 'Switch 2 IR Der' },
  ];

  const SPECIAL_TYPES: Array<{ id: NexusSpecialAction['type']; label: string; hint: string }> = [
    { id: 'Macro', label: 'Macro', hint: 'Códigos separados por / (ej: 162/67/162)' },
    { id: 'Program', label: 'Lanzar programa', hint: 'Ruta completa al ejecutable (.exe)' },
    { id: 'Profile', label: 'Cargar perfil', hint: 'Nombre exacto del perfil (con descarga opcional)' },
    { id: 'Key', label: 'Pulsar tecla', hint: 'Código VK (ej: 123 para F12)' },
    { id: 'MultiAction', label: 'Multi-Acción (toque/mantener/doble)', hint: 'toque,mantener,doble' },
    { id: 'BatteryCheck', label: 'Comprobar batería (LED)', hint: 'Muestra la batería en la barra de luz' },
    { id: 'DisconnectBT', label: 'Desconectar Bluetooth', hint: 'Apaga el mando inalámbrico' },
    { id: 'SASteeringWheelEmulationCalibrate', label: 'Calibrar volante', hint: 'Centra el eje de volante Sixaxis' },
    { id: 'GyroCalibrate', label: 'Calibrar giroscopio', hint: 'Recalibra deriva en reposo' },
  ];

  const MACRO_PRESETS: Array<{ name: string; codes: number[]; repeat: boolean }> = [
    { name: 'Alt + Tab', codes: [164, 9, 9, 164], repeat: false },
    { name: 'Doble clic izquierdo', codes: [256, 340, 256, 360, 256, 340, 256], repeat: false },
    { name: 'Turbo Cruz / A (mantener)', codes: [261, 350, 261, 350], repeat: true },
    { name: 'Captura F12 + pausa', codes: [123, 380, 123], repeat: false },
  ];

  let padModel = $state<PadModel>('dualsense');
  let selectedCtrl = $state('Cross');
  let filterText = $state('');
  let livePolling = $state(false);
  let pressedSet = $state<Set<string>>(new Set());
  let pollTimer: ReturnType<typeof setInterval> | undefined;

  // Remap form state (synced with selected control)
  let remapType = $state<'Default' | 'Button' | 'Key' | 'Macro'>('Default');
  let remapBtn = $state('A');
  let remapKey = $state(32);
  let remapScanCode = $state(false);
  let remapToggle = $state(false);
  let remapRumbleHeavy = $state(0);
  let remapRumbleLight = $state(0);
  let remapLedR = $state(0);
  let remapLedG = $state(0);
  let remapLedB = $state(0);
  let remapMouseSens = $state(0);

  // Shift layer form state
  let shiftTrigger = $state(0);
  let shiftType = $state<'Default' | 'Button' | 'Key' | 'Macro'>('Default');
  let shiftBtn = $state('Unbound');
  let shiftKey = $state(123);

  // Macro builder state
  let macroSteps = $state<Array<{ kind: 'key' | 'delay' | 'mouse' | 'rumble'; code: number; label: string }>>([]);
  let macroMode = $state<'once' | 'hold' | 'repeat'>('once');
  let macroTargetShift = $state(false);
  let macroDelayMs = $state(50);
  let macroRecording = $state(false);
  let lastRecordTs = 0;

  // Special action editor state
  let saName = $state('');
  let saControls = $state('PS/TouchLeft');
  let saType = $state<NexusSpecialAction['type']>('Macro');
  let saDetails = $state('');
  let saDelay = $state(0);
  let saExtras = $state('');
  let saEnabled = $state(true);

  // Sticks & Triggers sub-selector
  let stickSide = $state<'ls' | 'rs'>('ls');
  let triggerSide = $state<'l2' | 'r2'>('l2');

  const ed = $derived(nx.editorState);
  const tun = $derived(nx.tuning);

  const visibleHotspots = $derived(
    HOTSPOTS.filter((h) => !h.models || h.models.includes(padModel)),
  );

  const filteredMappings = $derived.by(() => {
    const q = filterText.trim().toLowerCase();
    const list = ed?.mappings ?? [];
    if (!q) return list;
    return list.filter(
      (m) =>
        m.control.toLowerCase().includes(q) ||
        m.actionBtn.toLowerCase().includes(q) ||
        m.actionType.toLowerCase().includes(q),
    );
  });

  function currentMappingFor(ctrl: string): NexusControlMapping {
    const found = ed?.mappings.find((m) => m.control.toLowerCase() === ctrl.toLowerCase());
    return (
      found ?? {
        control: ctrl,
        actionType: 'Default',
        actionBtn: 'None',
        actionKey: 0,
        actionMacro: [],
        keyType: 0,
        extras: '',
        shiftTrigger: 0,
        shiftActionType: 'Default',
        shiftActionBtn: 'None',
        shiftActionKey: 0,
        shiftActionMacro: [],
        shiftKeyType: 0,
        shiftExtras: '',
      }
    );
  }

  function selectControl(ctrl: string) {
    selectedCtrl = ctrl;
    const m = currentMappingFor(ctrl);
    remapType = (m.actionType as typeof remapType) || 'Default';
    remapBtn = m.actionBtn && m.actionBtn !== 'None' ? m.actionBtn : 'A';
    remapKey = m.actionKey || 32;
    remapScanCode = Boolean(m.keyType & 1);
    remapToggle = Boolean(m.keyType & 2);
    const ex = (m.extras || '').split(',').map((n) => Number.parseInt(n, 10) || 0);
    remapRumbleHeavy = ex[0] ?? 0;
    remapRumbleLight = ex[1] ?? 0;
    remapLedR = ex[3] ?? 0;
    remapLedG = ex[4] ?? 0;
    remapLedB = ex[5] ?? 0;
    remapMouseSens = ex[8] ?? 0;

    shiftTrigger = m.shiftTrigger || 0;
    shiftType = (m.shiftActionType as typeof shiftType) || 'Default';
    shiftBtn = m.shiftActionBtn && m.shiftActionBtn !== 'None' ? m.shiftActionBtn : 'Unbound';
    shiftKey = m.shiftActionKey || 123;
  }

  $effect(() => {
    if (ed) selectControl(selectedCtrl);
  });

  function buildExtrasString(): string {
    if (!remapRumbleHeavy && !remapRumbleLight && !remapLedR && !remapLedG && !remapLedB && !remapMouseSens) return '';
    return `${remapRumbleHeavy},${remapRumbleLight},0,${remapLedR},${remapLedG},${remapLedB},0,0,${remapMouseSens}`;
  }

  function applyBaseMapping() {
    const cur = currentMappingFor(selectedCtrl);
    let kt = 0;
    if (remapScanCode) kt |= 1;
    if (remapToggle) kt |= 2;
    if (remapType === 'Button' && remapBtn === 'Unbound') kt |= 4;
    void saveControlMapping(
      {
        ...cur,
        control: selectedCtrl,
        actionType: remapType,
        actionBtn: remapBtn,
        actionKey: remapKey,
        keyType: kt,
        extras: buildExtrasString(),
      },
      false,
    );
  }

  function applyShiftMapping() {
    const cur = currentMappingFor(selectedCtrl);
    let kt = 0;
    if (shiftType === 'Button' && shiftBtn === 'Unbound') kt |= 4;
    void saveControlMapping(
      {
        ...cur,
        control: selectedCtrl,
        shiftTrigger,
        shiftActionType: shiftType,
        shiftActionBtn: shiftBtn,
        shiftActionKey: shiftKey,
        shiftKeyType: kt,
      },
      true,
    );
  }

  function addMacroKey(label: string, vk: number) {
    macroSteps = [...macroSteps, { kind: 'key', code: vk, label: `Tecla ${label}` }];
  }
  function addMacroDelay(ms: number) {
    // DS4Windows encodes macro waits >= 300 as (300 + ms)
    const clamped = Math.max(10, Math.min(2000, ms));
    macroSteps = [...macroSteps, { kind: 'delay', code: 300 + clamped, label: `Espera ${clamped} ms` }];
  }
  function addMacroMouse(label: string, code: number) {
    macroSteps = [...macroSteps, { kind: 'mouse', code, label }];
  }
  function addMacroRumble() {
    macroSteps = [...macroSteps, { kind: 'rumble', code: 1000200, label: 'Pulso Rumble (200 ms)' }];
  }

  function saveMacroToControl() {
    const cur = currentMappingFor(selectedCtrl);
    const codes = macroSteps.map((s) => s.code);
    let kt = 8; // DS4KeyType.Macro
    if (macroMode === 'hold') kt |= 16;
    if (macroMode === 'repeat') kt |= 32;
    if (macroTargetShift) {
      void saveControlMapping(
        { ...cur, control: selectedCtrl, shiftTrigger: shiftTrigger || 12, shiftActionType: 'Macro', shiftActionMacro: codes, shiftKeyType: kt },
        true,
      );
    } else {
      void saveControlMapping(
        { ...cur, control: selectedCtrl, actionType: 'Macro', actionMacro: codes, keyType: kt },
        false,
      );
    }
  }

  function handleRecordKey(e: KeyboardEvent) {
    if (!macroRecording) return;
    e.preventDefault();
    const now = performance.now();
    if (lastRecordTs > 0) {
      const dt = Math.round(now - lastRecordTs);
      if (dt >= 25 && dt <= 2000) addMacroDelay(dt);
    }
    lastRecordTs = now;
    addMacroKey(e.key.toUpperCase(), e.keyCode || 32);
  }

  function submitSpecialAction() {
    if (!saName.trim()) return;
    void saveSpecialAction({
      name: saName.trim(),
      controls: saControls.trim() || 'PS/TouchLeft',
      type: saType,
      details: saDetails.trim(),
      delayTime: saDelay,
      extras: saExtras.trim(),
      enabledInProfile: saEnabled,
    });
  }

  function editSpecialAction(a: NexusSpecialAction) {
    saName = a.name;
    saControls = a.controls;
    saType = a.type;
    saDetails = a.details;
    saDelay = a.delayTime;
    saExtras = a.extras;
    saEnabled = a.enabledInProfile;
  }

  function patchTuning(mut: (t: NexusProfileTuning) => NexusProfileTuning) {
    if (!tun) return;
    void saveProfileTuning(mut($state.snapshot(tun)));
  }

  function patchStick(patch: Partial<NexusStickTuning>) {
    patchTuning((t) => {
      t[stickSide] = { ...t[stickSide], ...patch };
      return t;
    });
  }

  function patchTrigger(patch: Partial<NexusTriggerTuning>) {
    patchTuning((t) => {
      t[triggerSide] = { ...t[triggerSide], ...patch };
      return t;
    });
  }

  function toggleLivePolling() {
    livePolling = !livePolling;
    if (pollTimer) {
      clearInterval(pollTimer);
      pollTimer = undefined;
    }
    if (livePolling && isTauriRuntime()) {
      pollTimer = setInterval(async () => {
        try {
          const r = await nexusProfileEditorLiveInput(0);
          pressedSet = new Set(r.pressed ?? []);
        } catch {
          /* ignore transient poll error */
        }
      }, 90);
    } else {
      pressedSet = new Set();
    }
  }

  onMount(() => {
    window.addEventListener('keydown', handleRecordKey);
  });

  onDestroy(() => {
    window.removeEventListener('keydown', handleRecordKey);
    if (pollTimer) clearInterval(pollTimer);
  });
</script>

<div class="nxe-back" role="dialog" aria-modal="true" aria-label="Editor completo de perfiles Nexus">
  <div class="nxe-card glass">
    <header class="nxe-head">
      <div>
        <h2>Editor de perfiles Nexus</h2>
        <p>
          Perfil: <b>{nx.editorProfile}</b>
          {#if ed?.outputType} · Salida: <b>{ed.outputType}</b>{/if}
          {#if ed?.conflicts?.length} · <span class="nxe-warn-txt">{ed.conflicts.length} conflicto(s)</span>{/if}
        </p>
      </div>
      <div class="nxe-head-actions">
        <select
          class="nxe-select"
          aria-label="Perfil activo"
          value={nx.editorProfile}
          onchange={(e) => void refreshProfileEditor((e.target as HTMLSelectElement).value)}
        >
          {#if nx.profiles.length}
            {#each nx.profiles as p (p.name)}
              <option value={p.name}>{p.name}</option>
            {/each}
          {:else}
            <option value={nx.editorProfile}>{nx.editorProfile}</option>
          {/if}
        </select>
        <button type="button" class="nxe-btn sm" class:on={livePolling} onclick={toggleLivePolling}>
          {livePolling ? 'Entrada en vivo: ON' : 'Entrada en vivo'}
        </button>
        <button type="button" class="nxe-btn" onclick={closeProfileEditor}>Cerrar (B)</button>
      </div>
    </header>

    <div class="nxe-tabs" role="tablist">
      {#each TABS as t (t.id)}
        <button
          type="button"
          role="tab"
          class="nxe-tab"
          class:on={nx.editorTab === t.id}
          aria-selected={nx.editorTab === t.id}
          onclick={() => (nx.editorTab = t.id)}
        >
          {t.label}
        </button>
      {/each}
    </div>

    <div class="nxe-body">
      <!-- ═══ TAB 1: MAPA VISUAL Y REMAPEO (G8.1, G8.2) ═══ -->
      {#if nx.editorTab === 'map'}
        {#if ed?.conflicts?.length}
          <div class="nxe-warn">
            Conflictos de salida detectados: {ed.conflicts.join(' · ')}
          </div>
        {/if}

        <div class="nxe-grid-map">
          <div class="nxe-panel">
            <div class="nxe-bar">
              <strong>Mapa interactivo</strong>
              <div class="nxe-bar-a">
                {#each MODELS as m (m.id)}
                  <button type="button" class="nxe-btn xs" class:on={padModel === m.id} onclick={() => (padModel = m.id)}>
                    {m.label}
                  </button>
                {/each}
              </div>
            </div>

            <svg class="nxe-pad-svg" viewBox="0 0 420 240" role="img" aria-label="Mapa visual del mando">
              <!-- Stylized controller silhouette -->
              <path
                d="M 85 52 C 55 52, 36 86, 36 135 C 36 188, 60 222, 92 222 C 115 222, 130 198, 152 186 L 268 186 C 290 198, 305 222, 328 222 C 360 222, 384 188, 384 135 C 384 86, 365 52, 335 52 Z"
                class="nxe-pad-shell"
              />
              {#if padModel === 'dualsense' || padModel === 'edge' || padModel === 'ds4'}
                <rect x="158" y="62" width="104" height="52" rx="10" class="nxe-pad-touch" />
              {/if}
              {#each visibleHotspots as h (h.id)}
                {@const isSel = selectedCtrl === h.id}
                {@const isPressed = pressedSet.has(h.id)}
                {@const mapped = currentMappingFor(h.id).actionType !== 'Default'}
                <g
                  class="nxe-spot"
                  class:sel={isSel}
                  class:pressed={isPressed}
                  class:mapped
                  role="button"
                  tabindex="0"
                  aria-label={h.label}
                  onclick={() => selectControl(h.id)}
                  onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') selectControl(h.id); }}
                >
                  <circle cx={h.x} cy={h.y} r={isSel ? 15 : 12} />
                  <text x={h.x} y={h.y + 3.5} text-anchor="middle">{h.label.slice(0, 4)}</text>
                </g>
              {/each}
            </svg>

            <div class="nxe-filter-row">
              <input class="nxe-input" type="search" placeholder="Filtrar controles (ej: Cross, L2, Touch…)" bind:value={filterText} />
            </div>
            <div class="nxe-ctrl-list">
              {#each filteredMappings.slice(0, 24) as m (m.control)}
                <button
                  type="button"
                  class="nxe-ctrl-chip"
                  class:on={selectedCtrl === m.control}
                  class:live={pressedSet.has(m.control)}
                  onclick={() => selectControl(m.control)}
                >
                  <span>{m.control}</span>
                  <small>{m.actionType === 'Default' ? 'Por defecto' : m.actionType === 'Button' ? m.actionBtn : m.actionType}</small>
                </button>
              {/each}
            </div>
          </div>

          <div class="nxe-panel">
            <div class="nxe-bar">
              <strong>Control: {selectedCtrl}</strong>
              <button type="button" class="nxe-btn sm" onclick={() => void clearControlMapping(selectedCtrl, false)}>
                Por defecto
              </button>
            </div>

            <div class="nxe-bar-a">
              {#each [['Default', 'Por defecto'], ['Button', 'Mando / Ratón'], ['Key', 'Teclado']] as [id, lbl]}
                <button type="button" class="nxe-btn sm" class:on={remapType === id} onclick={() => (remapType = id as typeof remapType)}>
                  {lbl}
                </button>
              {/each}
              <button
                type="button"
                class="nxe-btn sm"
                class:on={remapType === 'Button' && remapBtn === 'Unbound'}
                onclick={() => { remapType = 'Button'; remapBtn = 'Unbound'; }}
              >
                Sin asignar
              </button>
            </div>

            {#if remapType === 'Button'}
              <label class="nxe-field">
                <span>Salida virtual (mando o ratón/rueda)</span>
                <select class="nxe-select" bind:value={remapBtn}>
                  {#each X360_OUTPUTS as o (o)}
                    <option value={o}>{o}</option>
                  {/each}
                </select>
              </label>
            {:else if remapType === 'Key'}
              <label class="nxe-field">
                <span>Tecla de destino (código VK)</span>
                <select class="nxe-select" bind:value={remapKey}>
                  {#each COMMON_KEYS as k (k.vk)}
                    <option value={k.vk}>{k.label} (VK {k.vk})</option>
                  {/each}
                </select>
              </label>
              <div class="nxe-bar-a">
                <label class="nxe-check"><input type="checkbox" bind:checked={remapScanCode} /> Scan Code (juegos DirectInput)</label>
                <label class="nxe-check"><input type="checkbox" bind:checked={remapToggle} /> Modo Toggle (mantener pulsada)</label>
              </div>
            {/if}

            <div class="nxe-subbox">
              <strong>Extras al pulsar (rumble, LED y sensibilidad)</strong>
              <div class="nxe-2col">
                <label class="nxe-slider"><span>Rumble grave: <b>{remapRumbleHeavy}</b></span><input type="range" min="0" max="255" bind:value={remapRumbleHeavy} /></label>
                <label class="nxe-slider"><span>Rumble agudo: <b>{remapRumbleLight}</b></span><input type="range" min="0" max="255" bind:value={remapRumbleLight} /></label>
                <label class="nxe-slider"><span>LED R/G/B: <b>{remapLedR},{remapLedG},{remapLedB}</b></span>
                  <div class="nxe-rgb">
                    <input type="number" min="0" max="255" bind:value={remapLedR} />
                    <input type="number" min="0" max="255" bind:value={remapLedG} />
                    <input type="number" min="0" max="255" bind:value={remapLedB} />
                  </div>
                </label>
                <label class="nxe-slider"><span>Sensibilidad ratón: <b>{remapMouseSens}</b></span><input type="range" min="0" max="255" bind:value={remapMouseSens} /></label>
              </div>
            </div>

            <button type="button" class="nxe-btn acc" onclick={applyBaseMapping}>Guardar remapeo de {selectedCtrl}</button>
          </div>
        </div>

      <!-- ═══ TAB 2: CAPAS SHIFT (G8.3) ═══ -->
      {:else if nx.editorTab === 'shift'}
        <div class="nxe-panel">
          <div class="nxe-bar">
            <strong>Shift Modifier para {selectedCtrl}</strong>
            <button type="button" class="nxe-btn sm" onclick={() => void clearControlMapping(selectedCtrl, true)}>Limpiar capa Shift</button>
          </div>
          <p class="nxe-muted">
            Mantén pulsado un disparador (incluye Fn/palancas DualSense Edge, Mute y sensores IR Switch 2) para que <b>{selectedCtrl}</b> ejecute una segunda acción.
          </p>
          <div class="nxe-2col">
            <label class="nxe-field">
              <span>Disparador Shift</span>
              <select class="nxe-select" bind:value={shiftTrigger}>
                {#each SHIFT_TRIGGERS as st (st.id)}
                  <option value={st.id}>{st.label}</option>
                {/each}
              </select>
            </label>
            <label class="nxe-field">
              <span>Tipo de acción en Shift</span>
              <select class="nxe-select" bind:value={shiftType}>
                <option value="Default">Sin asignar (Por defecto)</option>
                <option value="Button">Mando / Ratón</option>
                <option value="Key">Teclado</option>
                <option value="Macro">Macro</option>
              </select>
            </label>
          </div>
          {#if shiftType === 'Button'}
            <label class="nxe-field">
              <span>Salida en Shift</span>
              <select class="nxe-select" bind:value={shiftBtn}>
                {#each X360_OUTPUTS as o (o)}<option value={o}>{o}</option>{/each}
              </select>
            </label>
          {:else if shiftType === 'Key'}
            <label class="nxe-field">
              <span>Tecla en Shift</span>
              <select class="nxe-select" bind:value={shiftKey}>
                {#each COMMON_KEYS as k (k.vk)}<option value={k.vk}>{k.label} (VK {k.vk})</option>{/each}
              </select>
            </label>
          {/if}
          <button type="button" class="nxe-btn acc" onclick={applyShiftMapping}>Guardar Shift para {selectedCtrl}</button>
        </div>

      <!-- ═══ TAB 3: MACROS (G8.4) ═══ -->
      {:else if nx.editorTab === 'macros'}
        <div class="nxe-panel">
          <div class="nxe-bar">
            <strong>Grabador y Editor de Macros → {selectedCtrl}</strong>
            <div class="nxe-bar-a">
              <button
                type="button"
                class="nxe-btn sm"
                class:acc={macroRecording}
                onclick={() => { macroRecording = !macroRecording; lastRecordTs = 0; }}
              >
                {macroRecording ? 'Detener grabación (pulsa teclas)' : 'Grabar teclado en vivo'}
              </button>
              <button type="button" class="nxe-btn sm" onclick={() => (macroSteps = [])}>Vaciar</button>
            </div>
          </div>

          <div class="nxe-bar">
            <span>Presets rápidos:</span>
            <div class="nxe-bar-a">
              {#each MACRO_PRESETS as mp (mp.name)}
                <button
                  type="button"
                  class="nxe-btn xs"
                  onclick={() => {
                    macroSteps = mp.codes.map((c) => ({ kind: c >= 300 ? 'delay' : 'key', code: c, label: c >= 300 ? `Espera ${c - 300} ms` : `Código ${c}` }));
                    macroMode = mp.repeat ? 'repeat' : 'once';
                  }}
                >
                  {mp.name}
                </button>
              {/each}
            </div>
          </div>

          <div class="nxe-bar-a">
            {#each COMMON_KEYS.slice(0, 8) as k (k.vk)}
              <button type="button" class="nxe-btn xs" onclick={() => addMacroKey(k.label, k.vk)}>+ {k.label}</button>
            {/each}
            <button type="button" class="nxe-btn xs" onclick={() => addMacroMouse('Ratón 4', 259)}>+ Ratón 4</button>
            <button type="button" class="nxe-btn xs" onclick={() => addMacroMouse('Ratón 5', 260)}>+ Ratón 5</button>
            <button type="button" class="nxe-btn xs" onclick={addMacroRumble}>+ Rumble</button>
            <input class="nxe-input sm" type="number" min="10" max="2000" step="10" bind:value={macroDelayMs} />
            <button type="button" class="nxe-btn xs" onclick={() => addMacroDelay(macroDelayMs)}>+ Espera (ms)</button>
          </div>

          <div class="nxe-macro-seq">
            {#if macroSteps.length === 0}
              <span class="nxe-muted">Añade pasos o pulsa «Grabar teclado en vivo».</span>
            {:else}
              {#each macroSteps as st, idx (idx)}
                <button type="button" class="nxe-step-chip" onclick={() => (macroSteps = macroSteps.filter((_, i) => i !== idx))}>
                  {idx + 1}. {st.label} ×
                </button>
              {/each}
            {/if}
          </div>

          <div class="nxe-bar">
            <div class="nxe-bar-a">
              <button type="button" class="nxe-btn sm" class:on={macroMode === 'once'} onclick={() => (macroMode = 'once')}>Una vez</button>
              <button type="button" class="nxe-btn sm" class:on={macroMode === 'hold'} onclick={() => (macroMode = 'hold')}>Mantener</button>
              <button type="button" class="nxe-btn sm" class:on={macroMode === 'repeat'} onclick={() => (macroMode = 'repeat')}>Repetir al mantener</button>
              <label class="nxe-check"><input type="checkbox" bind:checked={macroTargetShift} /> Guardar en capa Shift</label>
            </div>
            <button type="button" class="nxe-btn acc" onclick={saveMacroToControl}>Asignar macro a {selectedCtrl}</button>
          </div>
        </div>

      <!-- ═══ TAB 4: ACCIONES ESPECIALES (G8.5) ═══ -->
      {:else if nx.editorTab === 'special'}
        <div class="nxe-grid-map">
          <div class="nxe-panel">
            <strong>Acciones guardadas ({ed?.specialActions.length ?? 0})</strong>
            <div class="nxe-sa-list">
              {#each ed?.specialActions ?? [] as a (a.name)}
                <div class="nxe-sa-row">
                  <div>
                    <b>{a.name}</b> <small>({a.type})</small>
                    <div class="nxe-muted">{a.controls} {a.enabledInProfile ? '· Activa en perfil' : ''}</div>
                  </div>
                  <div class="nxe-bar-a">
                    <button type="button" class="nxe-btn xs" onclick={() => editSpecialAction(a)}>Editar</button>
                    <button type="button" class="nxe-btn xs" onclick={() => void deleteSpecialAction(a.name)}>Borrar</button>
                  </div>
                </div>
              {/each}
            </div>
          </div>

          <div class="nxe-panel">
            <strong>Crear / editar Acción Especial</strong>
            <label class="nxe-field"><span>Nombre</span><input class="nxe-input" bind:value={saName} placeholder="Ej: Cambiar a Lectura" /></label>
            <label class="nxe-field"><span>Combo disparador (separado por /)</span><input class="nxe-input" bind:value={saControls} placeholder="PS/TouchLeft" /></label>
            <label class="nxe-field">
              <span>Tipo de acción</span>
              <select class="nxe-select" bind:value={saType}>
                {#each SPECIAL_TYPES as st (st.id)}
                  <option value={st.id}>{st.label}</option>
                {/each}
              </select>
            </label>
            <label class="nxe-field">
              <span>Detalles ({SPECIAL_TYPES.find((x) => x.id === saType)?.hint})</span>
              <input class="nxe-input" bind:value={saDetails} />
            </label>
            <div class="nxe-2col">
              <label class="nxe-field"><span>Retardo (s)</span><input class="nxe-input" type="number" step="0.1" min="0" bind:value={saDelay} /></label>
              <label class="nxe-field"><span>Extras (descarga / argumentos)</span><input class="nxe-input" bind:value={saExtras} /></label>
            </div>
            <label class="nxe-check"><input type="checkbox" bind:checked={saEnabled} /> Activar en el perfil «{nx.editorProfile}»</label>
            <button type="button" class="nxe-btn acc" onclick={submitSpecialAction}>Guardar acción especial</button>
          </div>
        </div>

      <!-- ═══ TAB 5: STICKS Y CURVAS BÉZIER SVG (G9.1, G9.2) ═══ -->
      {:else if nx.editorTab === 'sticks' && tun}
        {@const st = tun[stickSide]}
        <div class="nxe-bar">
          <div class="nxe-bar-a">
            <button type="button" class="nxe-btn sm" class:on={stickSide === 'ls'} onclick={() => (stickSide = 'ls')}>Stick Izquierdo (LS)</button>
            <button type="button" class="nxe-btn sm" class:on={stickSide === 'rs'} onclick={() => (stickSide = 'rs')}>Stick Derecho (RS)</button>
          </div>
          <div class="nxe-bar-a">
            <button type="button" class="nxe-btn sm" class:on={st.outputMode === 'Controls'} onclick={() => patchStick({ outputMode: 'Controls' })}>Modo Controles</button>
            <button type="button" class="nxe-btn sm" class:on={st.outputMode === 'FlickStick'} onclick={() => patchStick({ outputMode: 'FlickStick' })}>Flick Stick</button>
          </div>
        </div>

        <div class="nxe-grid-map">
          <div class="nxe-panel">
            <div class="nxe-2col">
              <label class="nxe-slider"><span>Deadzone ({st.deadZoneType}): <b>{st.deadZone}</b></span><input type="range" min="0" max="127" value={st.deadZone} oninput={(e) => patchStick({ deadZone: Number((e.target as HTMLInputElement).value) })} /></label>
              <label class="nxe-slider"><span>Anti-Deadzone: <b>{st.antiDeadZone}%</b></span><input type="range" min="0" max="100" value={st.antiDeadZone} oninput={(e) => patchStick({ antiDeadZone: Number((e.target as HTMLInputElement).value) })} /></label>
              <label class="nxe-slider"><span>Max Zone: <b>{st.maxZone}%</b></span><input type="range" min="10" max="100" value={st.maxZone} oninput={(e) => patchStick({ maxZone: Number((e.target as HTMLInputElement).value) })} /></label>
              <label class="nxe-slider"><span>Max Output: <b>{st.maxOutput}%</b></span><input type="range" min="10" max="100" value={st.maxOutput} oninput={(e) => patchStick({ maxOutput: Number((e.target as HTMLInputElement).value) })} /></label>
              <label class="nxe-slider"><span>Escala vertical: <b>{st.verticalScale}%</b></span><input type="range" min="10" max="200" value={st.verticalScale} oninput={(e) => patchStick({ verticalScale: Number((e.target as HTMLInputElement).value) })} /></label>
              <label class="nxe-slider"><span>Rotación: <b>{st.rotation}°</b></span><input type="range" min="-180" max="180" step="1" value={st.rotation} oninput={(e) => patchStick({ rotation: Number((e.target as HTMLInputElement).value) })} /></label>
              <label class="nxe-slider"><span>Fuzz: <b>{st.fuzz}</b></span><input type="range" min="0" max="100" value={st.fuzz} oninput={(e) => patchStick({ fuzz: Number((e.target as HTMLInputElement).value) })} /></label>
              <label class="nxe-slider"><span>Outer Bind: <b>{st.outerBindDeadZone}%</b></span><input type="range" min="5" max="100" value={st.outerBindDeadZone} oninput={(e) => patchStick({ outerBindDeadZone: Number((e.target as HTMLInputElement).value) })} /></label>
            </div>

            <div class="nxe-bar-a">
              <button type="button" class="nxe-btn xs" class:on={st.deadZoneType === 'Radial'} onclick={() => patchStick({ deadZoneType: 'Radial' })}>Radial</button>
              <button type="button" class="nxe-btn xs" class:on={st.deadZoneType === 'Axial'} onclick={() => patchStick({ deadZoneType: 'Axial' })}>Axial</button>
              <label class="nxe-check"><input type="checkbox" checked={st.maxOutputForce} onchange={(e) => patchStick({ maxOutputForce: (e.target as HTMLInputElement).checked })} /> Force Max Output</label>
              <label class="nxe-check"><input type="checkbox" checked={st.squareStick} onchange={(e) => patchStick({ squareStick: (e.target as HTMLInputElement).checked })} /> Square Stick</label>
              <label class="nxe-check"><input type="checkbox" checked={st.antiSnapback} onchange={(e) => patchStick({ antiSnapback: (e.target as HTMLInputElement).checked })} /> Anti-Snapback</label>
              <label class="nxe-check"><input type="checkbox" checked={st.deltaAccelEnabled} onchange={(e) => patchStick({ deltaAccelEnabled: (e.target as HTMLInputElement).checked })} /> Delta Accel</label>
            </div>

            {#if st.outputMode === 'FlickStick'}
              <div class="nxe-subbox">
                <strong>Calibración Flick Stick</strong>
                <div class="nxe-2col">
                  <label class="nxe-slider"><span>Real World Calib: <b>{st.flickRealWorldCalibration}</b></span><input type="range" min="0.5" max="20" step="0.1" value={st.flickRealWorldCalibration} oninput={(e) => patchStick({ flickRealWorldCalibration: Number((e.target as HTMLInputElement).value) })} /></label>
                  <label class="nxe-slider"><span>Umbral Flick: <b>{st.flickThreshold}</b></span><input type="range" min="0.1" max="1" step="0.05" value={st.flickThreshold} oninput={(e) => patchStick({ flickThreshold: Number((e.target as HTMLInputElement).value) })} /></label>
                  <label class="nxe-slider"><span>Tiempo Flick: <b>{st.flickTime} s</b></span><input type="range" min="0.02" max="0.5" step="0.02" value={st.flickTime} oninput={(e) => patchStick({ flickTime: Number((e.target as HTMLInputElement).value) })} /></label>
                </div>
              </div>
            {/if}
          </div>

          <BezierCurveEditor
            label={`Curva Bézier (${stickSide.toUpperCase()})`}
            mode={st.outCurveMode}
            customCurve={st.customCurve}
            onChange={(m, c) => patchStick({ outCurveMode: m, customCurve: c })}
          />
        </div>

      <!-- ═══ TAB 6: GATILLOS L2 / R2 (G9.3) ═══ -->
      {:else if nx.editorTab === 'triggers' && tun}
        {@const tr = tun[triggerSide]}
        <div class="nxe-bar-a">
          <button type="button" class="nxe-btn sm" class:on={triggerSide === 'l2'} onclick={() => (triggerSide = 'l2')}>Gatillo Izquierdo (L2)</button>
          <button type="button" class="nxe-btn sm" class:on={triggerSide === 'r2'} onclick={() => (triggerSide = 'r2')}>Gatillo Derecho (R2)</button>
        </div>
        <div class="nxe-grid-map">
          <div class="nxe-panel">
            <div class="nxe-2col">
              <label class="nxe-slider"><span>Deadzone: <b>{tr.deadZone}</b></span><input type="range" min="0" max="255" value={tr.deadZone} oninput={(e) => patchTrigger({ deadZone: Number((e.target as HTMLInputElement).value) })} /></label>
              <label class="nxe-slider"><span>Anti-Deadzone: <b>{tr.antiDeadZone}%</b></span><input type="range" min="0" max="100" value={tr.antiDeadZone} oninput={(e) => patchTrigger({ antiDeadZone: Number((e.target as HTMLInputElement).value) })} /></label>
              <label class="nxe-slider"><span>Max Zone: <b>{tr.maxZone}%</b></span><input type="range" min="10" max="100" value={tr.maxZone} oninput={(e) => patchTrigger({ maxZone: Number((e.target as HTMLInputElement).value) })} /></label>
              <label class="nxe-slider"><span>Sensibilidad: <b>{tr.sensitivity.toFixed(1)}×</b></span><input type="range" min="0.1" max="5" step="0.1" value={tr.sensitivity} oninput={(e) => patchTrigger({ sensitivity: Number((e.target as HTMLInputElement).value) })} /></label>
              <label class="nxe-slider"><span>Hip Fire: <b>{tr.hipFireMs} ms</b></span><input type="range" min="10" max="500" step="10" value={tr.hipFireMs} oninput={(e) => patchTrigger({ hipFireMs: Number((e.target as HTMLInputElement).value) })} /></label>
              <label class="nxe-field">
                <span>Modo Two-Stage (dos etapas)</span>
                <select class="nxe-select" value={tr.twoStageMode} onchange={(e) => patchTrigger({ twoStageMode: (e.target as HTMLSelectElement).value })}>
                  {#each ['Disabled', 'Normal', 'ExclusiveButtons', 'HairTrigger', 'HipFire', 'HipFireExclusiveButtons'] as m (m)}
                    <option value={m}>{m}</option>
                  {/each}
                </select>
              </label>
            </div>
          </div>
          <BezierCurveEditor
            label={`Curva Bézier (${triggerSide.toUpperCase()})`}
            mode={tr.outCurveMode}
            customCurve={tr.customCurve}
            onChange={(m, c) => patchTrigger({ outCurveMode: m, customCurve: c })}
          />
        </div>

      <!-- ═══ TAB 7: TOUCHPAD 5 MODOS (G9.3) ═══ -->
      {:else if nx.editorTab === 'touchpad' && tun}
        {@const tp = tun.touchpad}
        <div class="nxe-panel">
          <div class="nxe-bar">
            <strong>Modo de salida del panel táctil</strong>
            <div class="nxe-bar-a">
              {#each [['Mouse', 'Ratón'], ['Controls', 'Controles (4 zonas)'], ['MouseJoystick', 'Mouse Joystick'], ['AbsoluteMouse', 'Ratón Absoluto'], ['Passthru', 'Passthru']] as [id, lbl]}
                <button type="button" class="nxe-btn sm" class:on={tp.outMode === id} onclick={() => patchTuning((t) => { t.touchpad.outMode = id; return t; })}>{lbl}</button>
              {/each}
            </div>
          </div>
          <div class="nxe-2col">
            <label class="nxe-slider"><span>Sensibilidad cursor: <b>{tp.sensitivity}</b></span><input type="range" min="0" max="255" value={tp.sensitivity} oninput={(e) => patchTuning((t) => { t.touchpad.sensitivity = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-slider"><span>Sensibilidad scroll: <b>{tp.scrollSensitivity}</b></span><input type="range" min="0" max="100" value={tp.scrollSensitivity} oninput={(e) => patchTuning((t) => { t.touchpad.scrollSensitivity = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-slider"><span>Toque (Tap): <b>{tp.tapSensitivity}</b></span><input type="range" min="0" max="255" value={tp.tapSensitivity} oninput={(e) => patchTuning((t) => { t.touchpad.tapSensitivity = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-slider"><span>Fricción Trackball: <b>{tp.trackballFriction}</b></span><input type="range" min="0" max="100" value={tp.trackballFriction} oninput={(e) => patchTuning((t) => { t.touchpad.trackballFriction = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-slider"><span>Zona máx. Abs X: <b>{tp.absMaxZoneX}%</b></span><input type="range" min="10" max="100" value={tp.absMaxZoneX} oninput={(e) => patchTuning((t) => { t.touchpad.absMaxZoneX = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-slider"><span>Zona máx. Abs Y: <b>{tp.absMaxZoneY}%</b></span><input type="range" min="10" max="100" value={tp.absMaxZoneY} oninput={(e) => patchTuning((t) => { t.touchpad.absMaxZoneY = Number((e.target as HTMLInputElement).value); return t; })} /></label>
          </div>
          <div class="nxe-bar-a">
            <label class="nxe-check"><input type="checkbox" checked={tp.doubleTap} onchange={(e) => patchTuning((t) => { t.touchpad.doubleTap = (e.target as HTMLInputElement).checked; return t; })} /> Doble toque</label>
            <label class="nxe-check"><input type="checkbox" checked={tp.trackballEnabled} onchange={(e) => patchTuning((t) => { t.touchpad.trackballEnabled = (e.target as HTMLInputElement).checked; return t; })} /> Trackball con inercia</label>
            <label class="nxe-check"><input type="checkbox" checked={tp.jitterCompensation} onchange={(e) => patchTuning((t) => { t.touchpad.jitterCompensation = (e.target as HTMLInputElement).checked; return t; })} /> Compensación de temblor</label>
            <label class="nxe-check"><input type="checkbox" checked={tp.absSnapCenter} onchange={(e) => patchTuning((t) => { t.touchpad.absSnapCenter = (e.target as HTMLInputElement).checked; return t; })} /> Volver al centro (Abs)</label>
          </div>
        </div>

      <!-- ═══ TAB 8: GIROSCOPIO / SIXAXIS 6 MODOS (G9.4) ═══ -->
      {:else if nx.editorTab === 'gyro' && tun}
        {@const gy = tun.gyro}
        <div class="nxe-panel">
          <div class="nxe-bar">
            <strong>Modo de giroscopio / Sixaxis</strong>
            <div class="nxe-bar-a">
              {#each [['None', 'Apagado'], ['Controls', 'Controles / Volante'], ['Mouse', 'Ratón'], ['MouseJoystick', 'Mouse Joystick'], ['DirectionalSwipe', 'Swipe direccional'], ['Passthru', 'Passthru']] as [id, lbl]}
                <button type="button" class="nxe-btn sm" class:on={gy.outMode === id} onclick={() => patchTuning((t) => { t.gyro.outMode = id; return t; })}>{lbl}</button>
              {/each}
            </div>
          </div>
          <div class="nxe-2col">
            <label class="nxe-slider"><span>Sensibilidad: <b>{gy.sensitivity}</b></span><input type="range" min="1" max="500" value={gy.sensitivity} oninput={(e) => patchTuning((t) => { t.gyro.sensitivity = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-slider"><span>Escala vertical: <b>{gy.verticalScale}%</b></span><input type="range" min="10" max="300" value={gy.verticalScale} oninput={(e) => patchTuning((t) => { t.gyro.verticalScale = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-slider"><span>Deadzone: <b>{gy.deadZone}</b></span><input type="range" min="0" max="100" value={gy.deadZone} oninput={(e) => patchTuning((t) => { t.gyro.deadZone = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-slider"><span>OneEuro MinCutoff: <b>{gy.oneEuroMinCutoff.toFixed(2)}</b></span><input type="range" min="0.05" max="10" step="0.05" value={gy.oneEuroMinCutoff} oninput={(e) => patchTuning((t) => { t.gyro.oneEuroMinCutoff = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-slider"><span>OneEuro Beta: <b>{gy.oneEuroBeta.toFixed(2)}</b></span><input type="range" min="0" max="5" step="0.05" value={gy.oneEuroBeta} oninput={(e) => patchTuning((t) => { t.gyro.oneEuroBeta = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-slider"><span>Rango Volante 360°: <b>{gy.steeringWheelRange}°</b></span><input type="range" min="90" max="1080" step="30" value={gy.steeringWheelRange} oninput={(e) => patchTuning((t) => { t.gyro.steeringWheelRange = Number((e.target as HTMLInputElement).value); return t; })} /></label>
          </div>
          <div class="nxe-bar-a">
            <label class="nxe-check"><input type="checkbox" checked={gy.smoothingEnabled} onchange={(e) => patchTuning((t) => { t.gyro.smoothingEnabled = (e.target as HTMLInputElement).checked; return t; })} /> Suavizado OneEuroFilter</label>
            <label class="nxe-check"><input type="checkbox" checked={gy.triggerTurns} onchange={(e) => patchTuning((t) => { t.gyro.triggerTurns = (e.target as HTMLInputElement).checked; return t; })} /> Activación por disparador (si no, pausa)</label>
          </div>
        </div>

      <!-- ═══ TAB 9: VIBRACIÓN Y AVANZADO (G9.5) ═══ -->
      {:else if nx.editorTab === 'advanced' && tun}
        {@const adv = tun.advanced}
        <div class="nxe-panel">
          <div class="nxe-2col">
            <label class="nxe-slider"><span>Potencia de vibración (Boost): <b>{adv.rumbleBoost}%</b></span><input type="range" min="0" max="255" value={adv.rumbleBoost} oninput={(e) => patchTuning((t) => { t.advanced.rumbleBoost = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-slider"><span>Autostop vibración: <b>{adv.rumbleAutostopTime} ms</b></span><input type="range" min="0" max="10000" step="250" value={adv.rumbleAutostopTime} oninput={(e) => patchTuning((t) => { t.advanced.rumbleAutostopTime = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-slider"><span>Tasa BT Poll Rate: <b>{adv.btPollRate === 0 ? 'Máx (1 ms)' : `${adv.btPollRate} ms`}</b></span><input type="range" min="0" max="10" value={adv.btPollRate} oninput={(e) => patchTuning((t) => { t.advanced.btPollRate = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-slider"><span>Inactividad BT (apagar): <b>{adv.idleDisconnectTimeout} min</b></span><input type="range" min="0" max="60" value={adv.idleDisconnectTimeout} oninput={(e) => patchTuning((t) => { t.advanced.idleDisconnectTimeout = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-slider"><span>Debouncing de botones: <b>{adv.debouncingMs} ms</b></span><input type="range" min="0" max="50" value={adv.debouncingMs} oninput={(e) => patchTuning((t) => { t.advanced.debouncingMs = Number((e.target as HTMLInputElement).value); return t; })} /></label>
            <label class="nxe-field">
              <span>Modo háptico DualSense</span>
              <select class="nxe-select" value={adv.dualSenseRumbleMode} onchange={(e) => patchTuning((t) => { t.advanced.dualSenseRumbleMode = (e.target as HTMLSelectElement).value; return t; })}>
                <option value="Accurate">Accurate (háptica precisa)</option>
                <option value="Legacy">Legacy (clásico)</option>
                <option value="Disabled">Desactivado</option>
                <option value="Passthru">Passthru (nativo)</option>
              </select>
            </label>
          </div>
          <label class="nxe-check">
            <input type="checkbox" checked={adv.dinputOnly} onchange={(e) => patchTuning((t) => { t.advanced.dinputOnly = (e.target as HTMLInputElement).checked; return t; })} />
            Solo DirectInput (DinputOnly — sin mando virtual XInput)
          </label>
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .nxe-back {
    position: fixed; inset: 0; z-index: 96;
    display: grid; place-items: center; padding: 20px;
    background: var(--scrim); backdrop-filter: blur(10px);
  }
  .nxe-card {
    width: min(1140px, 100%); max-height: 100%;
    display: flex; flex-direction: column; gap: 12px;
    padding: 18px 20px; border-radius: var(--r-l);
    background: var(--face-hi); border: 1px solid var(--line);
    box-shadow: var(--sh-3); color: var(--ink);
  }
  .nxe-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap; }
  .nxe-head h2 { margin: 0; font: 800 var(--t-xl)/1.15 var(--round); }
  .nxe-head p { margin: 2px 0 0; font-size: var(--t-s); color: var(--ink-2); }
  .nxe-head-actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .nxe-warn-txt { color: var(--warn); font-weight: 700; }
  .nxe-tabs { display: flex; gap: 6px; flex-wrap: wrap; border-bottom: 1px solid var(--line); padding-bottom: 8px; }
  .nxe-tab {
    padding: 6px 12px; border-radius: var(--r-pill); border: 1px solid var(--line);
    background: var(--glass-in); color: var(--ink-2); font: 700 12px/1 var(--round); cursor: pointer;
  }
  .nxe-tab.on { background: var(--acc); color: var(--on); border-color: var(--acc); }
  .nxe-body { overflow-y: auto; flex: 1; display: flex; flex-direction: column; gap: 12px; }
  .nxe-grid-map { display: grid; grid-template-columns: 1.15fr 1fr; gap: 14px; align-items: start; }
  .nxe-panel {
    padding: 14px; border-radius: var(--r-l);
    background: var(--glass-in); border: 1px solid var(--line);
    display: flex; flex-direction: column; gap: 10px;
  }
  .nxe-subbox {
    padding: 10px 12px; border-radius: var(--r-m);
    background: color-mix(in srgb, var(--face) 55%, transparent); border: 1px solid var(--line);
    display: flex; flex-direction: column; gap: 8px; font-size: 12px;
  }
  .nxe-bar { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 8px; }
  .nxe-bar-a { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
  .nxe-2col { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
  .nxe-pad-svg { width: 100%; max-height: 225px; user-select: none; }
  .nxe-pad-shell { fill: color-mix(in srgb, var(--face) 75%, transparent); stroke: var(--line); stroke-width: 2; }
  .nxe-pad-touch { fill: color-mix(in srgb, var(--acc) 12%, var(--face)); stroke: var(--line); stroke-width: 1.5; }
  .nxe-spot { cursor: pointer; }
  .nxe-spot circle { fill: var(--face); stroke: var(--line); stroke-width: 1.5; }
  .nxe-spot text { fill: var(--ink); font: 700 8px/1 var(--round); pointer-events: none; }
  .nxe-spot.mapped circle { stroke: var(--acc); stroke-width: 2; }
  .nxe-spot.sel circle { fill: var(--acc); stroke: var(--on); stroke-width: 2; }
  .nxe-spot.sel text { fill: var(--on); }
  .nxe-spot.pressed circle { fill: var(--warn); stroke: var(--on); }
  .nxe-filter-row { display: flex; gap: 8px; }
  .nxe-ctrl-list { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 6px; max-height: 120px; overflow-y: auto; }
  .nxe-ctrl-chip {
    padding: 5px 8px; border-radius: var(--r-m); border: 1px solid var(--line);
    background: var(--face); color: var(--ink); text-align: left; font-size: 11px;
    display: flex; justify-content: space-between; gap: 4px; cursor: pointer;
  }
  .nxe-ctrl-chip small { color: var(--ink-2); }
  .nxe-ctrl-chip.on { border-color: var(--acc); background: color-mix(in srgb, var(--acc) 18%, var(--face)); }
  .nxe-ctrl-chip.live { border-color: var(--warn); }
  .nxe-field { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--ink-2); }
  .nxe-input, .nxe-select {
    padding: 7px 10px; border-radius: var(--r-m); border: 1px solid var(--line);
    background: var(--face); color: var(--ink); font: 600 13px/1.2 var(--round);
  }
  .nxe-input.sm { width: 84px; padding: 5px 8px; font-size: 12px; }
  .nxe-slider { display: flex; flex-direction: column; gap: 3px; font-size: 12px; color: var(--ink-2); }
  .nxe-slider input[type="range"] { width: 100%; accent-color: var(--acc); }
  .nxe-rgb { display: flex; gap: 4px; }
  .nxe-rgb input { width: 52px; padding: 3px 5px; border-radius: 6px; border: 1px solid var(--line); background: var(--face); color: var(--ink); }
  .nxe-check { display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: var(--ink); cursor: pointer; }
  .nxe-muted { color: var(--ink-2); font-size: 12px; margin: 0; }
  .nxe-warn {
    padding: 9px 12px; border-radius: var(--r-m); font-size: 12px;
    background: color-mix(in srgb, var(--warn) 16%, var(--glass-in));
    border: 1px solid color-mix(in srgb, var(--warn) 45%, var(--line));
  }
  .nxe-macro-seq {
    min-height: 54px; padding: 10px; border-radius: var(--r-m);
    background: var(--face); border: 1px solid var(--line);
    display: flex; flex-wrap: wrap; gap: 6px; align-items: center;
  }
  .nxe-step-chip {
    padding: 4px 9px; border-radius: var(--r-pill); border: 1px solid var(--acc);
    background: color-mix(in srgb, var(--acc) 16%, var(--face)); color: var(--ink);
    font: 700 11px/1 var(--round); cursor: pointer;
  }
  .nxe-sa-list { display: flex; flex-direction: column; gap: 8px; max-height: 300px; overflow-y: auto; }
  .nxe-sa-row {
    display: flex; justify-content: space-between; align-items: center; gap: 8px;
    padding: 8px 10px; border-radius: var(--r-m); background: var(--face); border: 1px solid var(--line);
    font-size: 12px;
  }
  .nxe-btn {
    padding: 7px 13px; border-radius: var(--r-m); border: 1px solid var(--line);
    background: var(--face); color: var(--ink); font: 700 var(--t-s)/1 var(--round); cursor: pointer;
  }
  .nxe-btn.sm { padding: 6px 10px; font-size: 12px; }
  .nxe-btn.xs { padding: 4px 8px; font-size: 11px; }
  .nxe-btn.on, .nxe-btn.acc { background: var(--acc); border-color: var(--acc); color: var(--on); }
</style>
