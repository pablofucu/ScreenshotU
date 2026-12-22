<script lang="ts">
  // Editor de perfiles, mapa visual, Shift, macros, sticks/curvas, gatillos, touchpad y giroscopio (Mesa unificada P-39 #1).
  import { onDestroy, onMount } from 'svelte';
  import { ic, SET_ICON } from '../lib/icons';
  import {
    clearControlMapping,
    cycleQuickSwitchProfile,
    deleteSpecialAction,
    nexusNextProfile,
    nx,
    refreshProfileEditor,
    saveControlMapping,
    saveProfileTuning,
    saveQuickSwitch,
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

  let { embedded: _embedded = false }: { embedded?: boolean } = $props();

  const I = (k: string) => ic(SET_ICON[k] ?? SET_ICON.sliders);

  type PadModel = 'dualsense' | 'edge' | 'ds4' | 'switch_pro' | 'joycon';

  const MODELS: Array<{ id: PadModel; label: string }> = [
    { id: 'dualsense', label: 'DualSense' },
    { id: 'edge', label: 'DualSense Edge' },
    { id: 'ds4', label: 'DualShock 4' },
    { id: 'switch_pro', label: 'Switch Pro' },
    { id: 'joycon', label: 'Joy-Con' },
  ];

  // Agrupación clara de las 9 pestañas antiguas en 5 categorías fáciles de recorrer con ratón.
  type SubGroup = 'map' | 'curves' | 'shift' | 'macros' | 'sensors';
  const SUB_TABS: Array<{ id: SubGroup; label: string }> = [
    { id: 'map', label: 'Mapa y botones' },
    { id: 'curves', label: 'Sticks y curvas' },
    { id: 'shift', label: 'Capas Shift' },
    { id: 'macros', label: 'Macros y acciones' },
    { id: 'sensors', label: 'Sensores y vibración' },
  ];

  const activeGroup = $derived.by((): SubGroup => {
    const t = nx.editorTab;
    if (t === 'sticks' || t === 'triggers') return 'curves';
    if (t === 'shift') return 'shift';
    if (t === 'macros' || t === 'special') return 'macros';
    if (t === 'touchpad' || t === 'gyro' || t === 'advanced') return 'sensors';
    return 'map';
  });

  function setGroup(g: SubGroup) {
    if (g === 'map') nx.editorTab = 'map';
    else if (g === 'curves') nx.editorTab = 'sticks';
    else if (g === 'shift') nx.editorTab = 'shift';
    else if (g === 'macros') nx.editorTab = 'macros';
    else nx.editorTab = 'touchpad';
  }

  interface PadHotspot {
    id: string;
    label: string;
    x: number;
    y: number;
    models?: PadModel[];
  }

  const HOTSPOTS: PadHotspot[] = [
    { id: 'L2', label: 'L2', x: 95, y: 18 },
    { id: 'L1', label: 'L1', x: 95, y: 56 },
    { id: 'R2', label: 'R2', x: 325, y: 18 },
    { id: 'R1', label: 'R1', x: 325, y: 56 },
    { id: 'Share', label: 'Cre.', x: 140, y: 80 },
    { id: 'Options', label: 'Opt.', x: 280, y: 80 },
    { id: 'TouchLeft', label: 'T.Izq', x: 184, y: 86, models: ['dualsense', 'edge', 'ds4'] },
    { id: 'TouchRight', label: 'T.Der', x: 236, y: 86, models: ['dualsense', 'edge', 'ds4'] },
    { id: 'DpadUp', label: 'Arr', x: 98, y: 108 },
    { id: 'DpadLeft', label: 'Izq', x: 70, y: 132 },
    { id: 'DpadRight', label: 'Der', x: 126, y: 132 },
    { id: 'DpadDown', label: 'Abj', x: 98, y: 156 },
    { id: 'Triangle', label: 'Tri', x: 322, y: 106 },
    { id: 'Square', label: 'Cua', x: 292, y: 132 },
    { id: 'Circle', label: 'Cír', x: 352, y: 132 },
    { id: 'Cross', label: 'Cruz', x: 322, y: 158 },
    { id: 'L3', label: 'L3', x: 154, y: 176 },
    { id: 'R3', label: 'R3', x: 266, y: 176 },
    { id: 'PS', label: 'PS', x: 210, y: 152 },
    { id: 'Mute', label: 'Mute', x: 210, y: 186, models: ['dualsense', 'edge'] },
    { id: 'FnL', label: 'FnL', x: 154, y: 212, models: ['edge'] },
    { id: 'FnR', label: 'FnR', x: 266, y: 212, models: ['edge'] },
    { id: 'BLP', label: 'Pal.I', x: 104, y: 212, models: ['edge'] },
    { id: 'BRP', label: 'Pal.D', x: 316, y: 212, models: ['edge'] },
    { id: 'Capture', label: 'Cap.', x: 176, y: 124, models: ['switch_pro', 'joycon'] },
    { id: 'Switch2C', label: 'C', x: 244, y: 124, models: ['switch_pro', 'joycon'] },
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

  const SHIFT_TRIGGERS: Array<{ id: number; label: string }> = [
    { id: 0, label: 'Ninguno' },
    { id: 1, label: 'Cruz / A' }, { id: 2, label: 'Círculo / B' }, { id: 3, label: 'Cuadrado / X' }, { id: 4, label: 'Triángulo / Y' },
    { id: 5, label: 'Options' }, { id: 6, label: 'Create / Share' },
    { id: 7, label: 'D-Pad Arriba' }, { id: 8, label: 'D-Pad Abajo' }, { id: 9, label: 'D-Pad Izquierda' }, { id: 10, label: 'D-Pad Derecha' },
    { id: 11, label: 'PS / Home' }, { id: 12, label: 'L1' }, { id: 13, label: 'R1' }, { id: 14, label: 'L2' }, { id: 15, label: 'R2' },
    { id: 16, label: 'L3' }, { id: 17, label: 'R3' },
    { id: 18, label: 'Touch Izquierdo' }, { id: 21, label: 'Touch Derecho' },
    { id: 22, label: 'Mute (DualSense)' }, { id: 23, label: 'FnL (Edge)' }, { id: 24, label: 'FnR (Edge)' },
    { id: 25, label: 'Palanca Izq (BLP)' }, { id: 26, label: 'Palanca Der (BRP)' },
  ];

  const SPECIAL_TYPES: Array<{ id: NexusSpecialAction['type']; label: string; hint: string }> = [
    { id: 'Macro', label: 'Macro', hint: 'Códigos separados por /' },
    { id: 'Program', label: 'Lanzar programa', hint: 'Ruta al ejecutable (.exe)' },
    { id: 'Profile', label: 'Cargar perfil', hint: 'Nombre del perfil' },
    { id: 'Key', label: 'Pulsar tecla', hint: 'Código VK (ej: 123 para F12)' },
    { id: 'MultiAction', label: 'Multi-Acción', hint: 'toque, mantener, doble' },
    { id: 'BatteryCheck', label: 'Comprobar batería (LED)', hint: 'Muestra la carga en la barra' },
    { id: 'DisconnectBT', label: 'Desconectar Bluetooth', hint: 'Apaga el mando inalámbrico' },
    { id: 'GyroCalibrate', label: 'Calibrar giroscopio', hint: 'Recalibra deriva en reposo' },
  ];

  const MACRO_PRESETS: Array<{ name: string; codes: number[]; repeat: boolean }> = [
    { name: 'Alt + Tab', codes: [164, 9, 9, 164], repeat: false },
    { name: 'Doble clic', codes: [256, 340, 256, 360, 256, 340, 256], repeat: false },
    { name: 'Turbo Cruz / A', codes: [261, 350, 261, 350], repeat: true },
    { name: 'Captura F12', codes: [123, 380, 123], repeat: false },
  ];

  let padModel = $state<PadModel>('dualsense');
  let selectedCtrl = $state('Cross');
  let filterText = $state('');
  let livePolling = $state(false);
  let autoPickPressed = $state(true);
  let pressedSet = $state<Set<string>>(new Set());
  let pollTimer: ReturnType<typeof setInterval> | undefined;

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

  let shiftTrigger = $state(0);
  let shiftType = $state<'Default' | 'Button' | 'Key' | 'Macro'>('Default');
  let shiftBtn = $state('Unbound');
  let shiftKey = $state(123);

  let macroSteps = $state<Array<{ kind: 'key' | 'delay' | 'mouse' | 'rumble'; code: number; label: string }>>([]);
  let macroMode = $state<'once' | 'hold' | 'repeat'>('once');
  let macroTargetShift = $state(false);
  let macroDelayMs = $state(50);
  let macroRecording = $state(false);
  let lastRecordTs = 0;

  let saName = $state('');
  let saControls = $state('PS/TouchLeft');
  let saType = $state<NexusSpecialAction['type']>('Macro');
  let saDetails = $state('');
  let saDelay = $state(0);
  let saExtras = $state('');
  let saEnabled = $state(true);

  let stickSide = $state<'ls' | 'rs'>('ls');
  let triggerSide = $state<'l2' | 'r2'>('l2');

  const ed = $derived(nx.editorState);
  const tun = $derived(nx.tuning);
  const profileNames = $derived.by(() => {
    const base = new Set<string>(['Default', 'Visor-Lectura', 'Visor-Switch-Gyro']);
    for (const p of nx.profiles) {
      if (p.name) base.add(p.name);
    }
    if (nx.editorProfile) base.add(nx.editorProfile);
    if (nx.quickSwitch.muteProfileA) base.add(nx.quickSwitch.muteProfileA);
    if (nx.quickSwitch.muteProfileB) base.add(nx.quickSwitch.muteProfileB);
    return Array.from(base);
  });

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
    let kt = 8;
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
          const list = r.pressed ?? [];
          pressedSet = new Set(list);
          if (autoPickPressed && list.length > 0 && HOTSPOTS.some((h) => h.id === list[0]) && selectedCtrl !== list[0]) {
            selectControl(list[0]);
          }
        } catch {
          /* ignore */
        }
      }, 90);
    } else {
      pressedSet = new Set();
    }
  }

  onMount(() => window.addEventListener('keydown', handleRecordKey));
  onDestroy(() => {
    window.removeEventListener('keydown', handleRecordKey);
    if (pollTimer) clearInterval(pollTimer);
  });
</script>

<div class="nxm-view">
  <header class="nxm-head">
    <div>
      <h2>Perfiles y mapa</h2>
      <p>Elige un botón con el mando o ratón, ajusta curvas Bézier, touchpad, botón Mute y giroscopio.</p>
    </div>
    <div class="nxm-chips">
      <select
        class="nxm-select nxe-psel"
        aria-label="Perfil activo"
        value={nx.editorProfile}
        onchange={(e) => void refreshProfileEditor((e.target as HTMLSelectElement).value)}
      >
        {#each profileNames as name (name)}
          <option value={name}>{name}</option>
        {/each}
      </select>
      <button type="button" class="nxm-btn" onclick={() => void refreshProfileEditor(nexusNextProfile(nx.editorProfile))}>
        Siguiente perfil
      </button>
      <button type="button" class="nxm-btn" class:on={livePolling} onclick={toggleLivePolling}>
        {livePolling ? 'Detectar: Activo' : 'Detectar botón'}
      </button>
    </div>
  </header>

  <div class="nxm-chips" role="tablist">
    {#each SUB_TABS as t (t.id)}
      <button type="button" role="tab" class="chip" class:on={activeGroup === t.id} aria-selected={activeGroup === t.id} onclick={() => setGroup(t.id)}>
        {t.label}
      </button>
    {/each}
  </div>

  {#if ed?.conflicts?.length}
    <div class="nxm-notice warn">
      Conflictos de salida detectados: {ed.conflicts.join(' · ')}
    </div>
  {/if}

  {#if activeGroup === 'map'}
    <div class="nxm-g2">
      <div class="nxm-card">
        <div class="nxm-row">
          <h3>Mapa del mando</h3>
          <select class="nxm-select nxe-msel" bind:value={padModel} aria-label="Modelo del mando">
            {#each MODELS as m (m.id)}
              <option value={m.id}>{m.label}</option>
            {/each}
          </select>
        </div>

        <svg class="nxe-svg" viewBox="0 0 420 236" role="img" aria-label="Mapa visual del mando">
          <path
            d="M 85 52 C 55 52, 36 86, 36 135 C 36 188, 60 222, 92 222 C 115 222, 130 198, 152 186 L 268 186 C 290 198, 305 222, 328 222 C 360 222, 384 188, 384 135 C 384 86, 365 52, 335 52 Z"
            class="nxe-shell"
          />
          {#if padModel === 'dualsense' || padModel === 'edge' || padModel === 'ds4'}
            <rect x="158" y="62" width="104" height="52" rx="10" class="nxe-touch" />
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
              <circle cx={h.x} cy={h.y} r={isSel ? 16 : 13} />
              <text x={h.x} y={h.y + 3.5} text-anchor="middle">{h.label}</text>
            </g>
          {/each}
        </svg>

        <input class="nxm-input" type="search" placeholder="Filtrar controles (Cruz, L2, Touch...)" bind:value={filterText} />
        <div class="nxe-list">
          {#each filteredMappings.slice(0, 18) as m (m.control)}
            <button
              type="button"
              class="nxm-btn sm nxe-item"
              class:on={selectedCtrl === m.control}
              onclick={() => selectControl(m.control)}
            >
              <span>{m.control}</span>
              <span class="nxm-muted">{m.actionType === 'Default' ? 'Defecto' : m.actionType === 'Button' ? m.actionBtn : m.actionType}</span>
            </button>
          {/each}
        </div>
      </div>

      <div class="nxm-card">
        <div class="nxm-row">
          <h3>Botón: {selectedCtrl}</h3>
          <button type="button" class="nxm-btn sm" onclick={() => void clearControlMapping(selectedCtrl, false)}>
            Restaurar
          </button>
        </div>

        <div class="nxm-chips">
          {#each [['Default', 'Por defecto'], ['Button', 'Mando / Ratón'], ['Key', 'Teclado']] as [id, lbl]}
            <button type="button" class="chip" class:on={remapType === id} onclick={() => (remapType = id as typeof remapType)}>
              {lbl}
            </button>
          {/each}
          <button
            type="button"
            class="chip"
            class:on={remapType === 'Button' && remapBtn === 'Unbound'}
            onclick={() => { remapType = 'Button'; remapBtn = 'Unbound'; }}
          >
            Sin asignar
          </button>
        </div>

        {#if remapType === 'Button'}
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>Salida virtual</span></span>
            <select class="nxm-select" bind:value={remapBtn}>
              {#each X360_OUTPUTS as o (o)}
                <option value={o}>{o}</option>
              {/each}
            </select>
          </label>
        {:else if remapType === 'Key'}
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>Tecla de destino</span></span>
            <select class="nxm-select" bind:value={remapKey}>
              {#each COMMON_KEYS as k (k.vk)}
                <option value={k.vk}>{k.label}</option>
              {/each}
            </select>
          </label>
          <div class="nxm-set-row">
            <div class="nxm-set-txt"><b>Mantener pulsada (Toggle)</b></div>
            <button type="button" class="nxm-sw" class:on={remapToggle} aria-label="Alternar modo Toggle" onclick={() => (remapToggle = !remapToggle)}><i></i></button>
          </div>
          <div class="nxm-set-row">
            <div class="nxm-set-txt"><b>Usar Scan Code</b><small>Útil en juegos clásicos</small></div>
            <button type="button" class="nxm-sw" class:on={remapScanCode} aria-label="Alternar Scan Code" onclick={() => (remapScanCode = !remapScanCode)}><i></i></button>
          </div>
        {/if}

        <details class="nxm-adv">
          <summary>
            <span>Extras al pulsar</span>
            <span class="nxm-sum-sub">Vibración, LED y ratón</span>
            <span class="nxm-chev">{@html I('chevR')}</span>
          </summary>
          <div class="nxm-adv-body">
            <div class="nxm-g2-tight">
              <label class="nxm-field"><span class="nxm-field-lbl"><span>Rumble grave</span><b>{remapRumbleHeavy}</b></span><input type="range" class="nxm-slider" min="0" max="255" bind:value={remapRumbleHeavy} /></label>
              <label class="nxm-field"><span class="nxm-field-lbl"><span>Rumble agudo</span><b>{remapRumbleLight}</b></span><input type="range" class="nxm-slider" min="0" max="255" bind:value={remapRumbleLight} /></label>
            </div>
            <label class="nxm-field"><span class="nxm-field-lbl"><span>Sensibilidad ratón</span><b>{remapMouseSens}</b></span><input type="range" class="nxm-slider" min="0" max="255" bind:value={remapMouseSens} /></label>
          </div>
        </details>

        <button type="button" class="b-main nxe-save" onclick={applyBaseMapping}>Guardar remapeo</button>
      </div>
    </div>

  {:else if activeGroup === 'curves' && !tun}
    <div class="nxm-card">
      <h3>Curvas y zonas muertas</h3>
      <p class="nxm-muted">Cargando ajustes finos del perfil «{nx.editorProfile}»...</p>
      <button type="button" class="nxm-btn sm nxe-save" onclick={() => void refreshProfileEditor(nx.editorProfile)}>Reintentar</button>
    </div>
  {:else if activeGroup === 'curves' && tun}
    <div class="nxm-row">
      <div class="nxm-chips">
        <button type="button" class="chip" class:on={nx.editorTab !== 'triggers'} onclick={() => (nx.editorTab = 'sticks')}>Sticks</button>
        <button type="button" class="chip" class:on={nx.editorTab === 'triggers'} onclick={() => (nx.editorTab = 'triggers')}>Gatillos L2 / R2</button>
      </div>
      {#if nx.editorTab !== 'triggers'}
        <div class="nxm-chips">
          <button type="button" class="chip" class:on={stickSide === 'ls'} onclick={() => (stickSide = 'ls')}>Stick izquierdo</button>
          <button type="button" class="chip" class:on={stickSide === 'rs'} onclick={() => (stickSide = 'rs')}>Stick derecho</button>
        </div>
      {:else}
        <div class="nxm-chips">
          <button type="button" class="chip" class:on={triggerSide === 'l2'} onclick={() => (triggerSide = 'l2')}>Gatillo L2</button>
          <button type="button" class="chip" class:on={triggerSide === 'r2'} onclick={() => (triggerSide = 'r2')}>Gatillo R2</button>
        </div>
      {/if}
    </div>

    {#if nx.editorTab !== 'triggers'}
      {@const st = tun[stickSide]}
      <div class="nxm-g2">
        <div class="nxm-card">
          <div class="nxm-g2-tight">
            <label class="nxm-field"><span class="nxm-field-lbl"><span>Zona muerta</span><b>{st.deadZone}</b></span><input type="range" class="nxm-slider" min="0" max="127" value={st.deadZone} oninput={(e) => patchStick({ deadZone: Number((e.target as HTMLInputElement).value) })} /></label>
            <label class="nxm-field"><span class="nxm-field-lbl"><span>Anti-zona muerta</span><b>{st.antiDeadZone}%</b></span><input type="range" class="nxm-slider" min="0" max="100" value={st.antiDeadZone} oninput={(e) => patchStick({ antiDeadZone: Number((e.target as HTMLInputElement).value) })} /></label>
            <label class="nxm-field"><span class="nxm-field-lbl"><span>Zona máxima</span><b>{st.maxZone}%</b></span><input type="range" class="nxm-slider" min="10" max="100" value={st.maxZone} oninput={(e) => patchStick({ maxZone: Number((e.target as HTMLInputElement).value) })} /></label>
            <label class="nxm-field"><span class="nxm-field-lbl"><span>Escala vertical</span><b>{st.verticalScale}%</b></span><input type="range" class="nxm-slider" min="10" max="200" value={st.verticalScale} oninput={(e) => patchStick({ verticalScale: Number((e.target as HTMLInputElement).value) })} /></label>
          </div>
          <div class="nxm-chips">
            <button type="button" class="chip" class:on={st.deadZoneType === 'Radial'} onclick={() => patchStick({ deadZoneType: 'Radial' })}>Radial</button>
            <button type="button" class="chip" class:on={st.deadZoneType === 'Axial'} onclick={() => patchStick({ deadZoneType: 'Axial' })}>Axial</button>
            <button type="button" class="chip" class:on={st.outputMode === 'FlickStick'} onclick={() => patchStick({ outputMode: st.outputMode === 'FlickStick' ? 'Controls' : 'FlickStick' })}>Flick Stick</button>
          </div>
          <div class="nxm-set-row">
            <div class="nxm-set-txt"><b>Anti-snapback</b><small>Evita rebotes al soltar el stick</small></div>
            <button type="button" class="nxm-sw" class:on={st.antiSnapback} aria-label="Alternar anti-snapback" onclick={() => patchStick({ antiSnapback: !st.antiSnapback })}><i></i></button>
          </div>
          <div class="nxm-set-row">
            <div class="nxm-set-txt"><b>Stick cuadrado</b><small>Alcanza las diagonales al 100%</small></div>
            <button type="button" class="nxm-sw" class:on={st.squareStick} aria-label="Alternar stick cuadrado" onclick={() => patchStick({ squareStick: !st.squareStick })}><i></i></button>
          </div>
        </div>
        <BezierCurveEditor
          label={`Curva Bézier (${stickSide.toUpperCase()})`}
          mode={st.outCurveMode}
          customCurve={st.customCurve}
          onChange={(m, c) => patchStick({ outCurveMode: m, customCurve: c })}
        />
      </div>
    {:else}
      {@const tr = tun[triggerSide]}
      <div class="nxm-g2">
        <div class="nxm-card">
          <div class="nxm-g2-tight">
            <label class="nxm-field"><span class="nxm-field-lbl"><span>Zona muerta</span><b>{tr.deadZone}</b></span><input type="range" class="nxm-slider" min="0" max="255" value={tr.deadZone} oninput={(e) => patchTrigger({ deadZone: Number((e.target as HTMLInputElement).value) })} /></label>
            <label class="nxm-field"><span class="nxm-field-lbl"><span>Anti-zona muerta</span><b>{tr.antiDeadZone}%</b></span><input type="range" class="nxm-slider" min="0" max="100" value={tr.antiDeadZone} oninput={(e) => patchTrigger({ antiDeadZone: Number((e.target as HTMLInputElement).value) })} /></label>
            <label class="nxm-field"><span class="nxm-field-lbl"><span>Zona máxima</span><b>{tr.maxZone}%</b></span><input type="range" class="nxm-slider" min="10" max="100" value={tr.maxZone} oninput={(e) => patchTrigger({ maxZone: Number((e.target as HTMLInputElement).value) })} /></label>
            <label class="nxm-field"><span class="nxm-field-lbl"><span>Sensibilidad</span><b>{tr.sensitivity.toFixed(1)}×</b></span><input type="range" class="nxm-slider" min="0.1" max="5" step="0.1" value={tr.sensitivity} oninput={(e) => patchTrigger({ sensitivity: Number((e.target as HTMLInputElement).value) })} /></label>
          </div>
          <label class="nxm-field">
            <span class="nxm-field-lbl"><span>Modo en dos etapas</span></span>
            <select class="nxm-select" value={tr.twoStageMode} onchange={(e) => patchTrigger({ twoStageMode: (e.target as HTMLSelectElement).value })}>
              <option value="Disabled">Desactivado</option>
              <option value="Normal">Normal</option>
              <option value="HairTrigger">Disparo rápido</option>
              <option value="HipFire">Hip-fire</option>
            </select>
          </label>
        </div>
        <BezierCurveEditor
          label={`Curva Bézier (${triggerSide.toUpperCase()})`}
          mode={tr.outCurveMode}
          customCurve={tr.customCurve}
          onChange={(m, c) => patchTrigger({ outCurveMode: m, customCurve: c })}
        />
      </div>
    {/if}

  {:else if activeGroup === 'shift'}
    <div class="nxm-card">
      <div class="nxm-row">
        <h3>Capa secundaria (Shift) para {selectedCtrl}</h3>
        <button type="button" class="nxm-btn sm" onclick={() => void clearControlMapping(selectedCtrl, true)}>Limpiar Shift</button>
      </div>
      <p class="nxm-muted">Mientras mantienes pulsado el disparador, <b>{selectedCtrl}</b> ejecuta esta segunda acción.</p>
      <div class="nxm-g2">
        <label class="nxm-field">
          <span class="nxm-field-lbl"><span>Disparador Shift</span></span>
          <select class="nxm-select" bind:value={shiftTrigger}>
            {#each SHIFT_TRIGGERS as st (st.id)}
              <option value={st.id}>{st.label}</option>
            {/each}
          </select>
        </label>
        <label class="nxm-field">
          <span class="nxm-field-lbl"><span>Tipo de acción</span></span>
          <select class="nxm-select" bind:value={shiftType}>
            <option value="Default">Por defecto</option>
            <option value="Button">Mando / Ratón</option>
            <option value="Key">Teclado</option>
            <option value="Macro">Macro</option>
          </select>
        </label>
      </div>
      {#if shiftType === 'Button'}
        <label class="nxm-field">
          <span class="nxm-field-lbl"><span>Salida en Shift</span></span>
          <select class="nxm-select" bind:value={shiftBtn}>
            {#each X360_OUTPUTS as o (o)}<option value={o}>{o}</option>{/each}
          </select>
        </label>
      {:else if shiftType === 'Key'}
        <label class="nxm-field">
          <span class="nxm-field-lbl"><span>Tecla en Shift</span></span>
          <select class="nxm-select" bind:value={shiftKey}>
            {#each COMMON_KEYS as k (k.vk)}<option value={k.vk}>{k.label}</option>{/each}
          </select>
        </label>
      {/if}
      <button type="button" class="b-main nxe-save" onclick={applyShiftMapping}>Guardar Shift</button>
    </div>

  {:else if activeGroup === 'macros'}
    <div class="nxm-card">
      <div class="nxm-row">
        <h3>Macros para {selectedCtrl}</h3>
        <div class="nxm-chips">
          <button type="button" class="nxm-btn sm" class:on={macroRecording} onclick={() => { macroRecording = !macroRecording; lastRecordTs = 0; }}>
            {macroRecording ? 'Detener grabación' : 'Grabar teclado'}
          </button>
          <button type="button" class="nxm-btn sm" onclick={() => (macroSteps = [])}>Vaciar</button>
        </div>
      </div>
      <div class="nxm-chips">
        {#each MACRO_PRESETS as mp (mp.name)}
          <button
            type="button"
            class="chip"
            onclick={() => {
              macroSteps = mp.codes.map((c) => ({ kind: c >= 300 ? 'delay' : 'key', code: c, label: c >= 300 ? `Espera ${c - 300} ms` : `Código ${c}` }));
              macroMode = mp.repeat ? 'repeat' : 'once';
            }}
          >
            {mp.name}
          </button>
        {/each}
      </div>
      <div class="nxm-chips">
        {#each COMMON_KEYS.slice(0, 7) as k (k.vk)}
          <button type="button" class="nxm-btn sm" onclick={() => addMacroKey(k.label, k.vk)}>+ {k.label}</button>
        {/each}
        <button type="button" class="nxm-btn sm" onclick={() => addMacroMouse('Ratón 4', 259)}>+ Ratón 4</button>
        <button type="button" class="nxm-btn sm" onclick={addMacroRumble}>+ Rumble</button>
        <button type="button" class="nxm-btn sm" onclick={() => addMacroDelay(macroDelayMs)}>+ Espera {macroDelayMs} ms</button>
      </div>
      <div class="nxm-subbox nxe-seq">
        {#if macroSteps.length === 0}
          <span class="nxm-muted">Añade pasos o pulsa Grabar teclado.</span>
        {:else}
          <div class="nxm-chips">
            {#each macroSteps as st, idx (idx)}
              <button type="button" class="chip on" onclick={() => (macroSteps = macroSteps.filter((_, i) => i !== idx))}>
                {idx + 1}. {st.label} ×
              </button>
            {/each}
          </div>
        {/if}
      </div>
      <div class="nxm-row">
        <div class="nxm-chips">
          <button type="button" class="chip" class:on={macroMode === 'once'} onclick={() => (macroMode = 'once')}>Una vez</button>
          <button type="button" class="chip" class:on={macroMode === 'hold'} onclick={() => (macroMode = 'hold')}>Mantener</button>
          <button type="button" class="chip" class:on={macroMode === 'repeat'} onclick={() => (macroMode = 'repeat')}>Repetir</button>
          <button type="button" class="nxm-btn sm" class:on={macroTargetShift} onclick={() => (macroTargetShift = !macroTargetShift)}>
            En capa Shift: {macroTargetShift ? 'Sí' : 'No'}
          </button>
        </div>
        <button type="button" class="b-main nxe-save" onclick={saveMacroToControl}>Asignar macro</button>
      </div>
    </div>

    <details class="nxm-adv">
      <summary>
        <span>Acciones especiales ({ed?.specialActions.length ?? 0})</span>
        <span class="nxm-sum-sub">Combos para lanzar apps, perfiles o calibrar</span>
        <span class="nxm-chev">{@html I('chevR')}</span>
      </summary>
      <div class="nxm-adv-body">
        <div class="nxm-g2">
          <div class="nxm-stack">
            {#if !(ed?.specialActions?.length)}
              <p class="nxm-muted">No hay acciones especiales guardadas en este perfil.</p>
            {:else}
              {#each ed.specialActions as a (a.name)}
                <div class="nxm-subbox">
                  <div class="nxm-row">
                    <b>{a.name}</b>
                    <span class="nxm-tag">{a.type}</span>
                  </div>
                  <p class="nxm-muted">{a.controls}</p>
                  <div class="nxm-chips">
                    <button type="button" class="nxm-btn sm" onclick={() => editSpecialAction(a)}>Editar</button>
                    <button type="button" class="nxm-btn sm danger" onclick={() => void deleteSpecialAction(a.name)}>Borrar</button>
                  </div>
                </div>
              {/each}
            {/if}
          </div>
          <div class="nxm-stack">
            <label class="nxm-field"><span class="nxm-field-lbl"><span>Nombre</span></span><input class="nxm-input" bind:value={saName} placeholder="Ej: Modo lectura" /></label>
            <label class="nxm-field"><span class="nxm-field-lbl"><span>Combo disparador</span></span><input class="nxm-input" bind:value={saControls} placeholder="PS/TouchLeft" /></label>
            <label class="nxm-field">
              <span class="nxm-field-lbl"><span>Tipo</span></span>
              <select class="nxm-select" bind:value={saType}>
                {#each SPECIAL_TYPES as st (st.id)}
                  <option value={st.id}>{st.label}</option>
                {/each}
              </select>
            </label>
            <label class="nxm-field"><span class="nxm-field-lbl"><span>Detalles</span></span><input class="nxm-input" bind:value={saDetails} /></label>
            <button type="button" class="nxm-btn acc nxe-save" onclick={submitSpecialAction}>Guardar acción</button>
          </div>
        </div>
      </div>
    </details>

  {:else if activeGroup === 'sensors' && !tun}
    <div class="nxm-card">
      <h3>Sensores, touchpad, botón Mute y vibración</h3>
      <p class="nxm-muted">Cargando ajustes de sensores del perfil «{nx.editorProfile}»...</p>
      <button type="button" class="nxm-btn sm nxe-save" onclick={() => void refreshProfileEditor(nx.editorProfile)}>Reintentar</button>
    </div>
  {:else if activeGroup === 'sensors' && tun}
    {@const tp = tun.touchpad}
    {@const gy = tun.gyro}
    {@const adv = tun.advanced}
    <div class="nxm-card">
      <div class="nxm-row">
        <div>
          <h3>Cambio rápido de perfil (Touchpad y botón Mute)</h3>
          <p class="nxm-muted">Alterna entre juego y lectura desde el sofá sin abrir menús.</p>
        </div>
        <button type="button" class="nxm-btn sm acc" onclick={() => void cycleQuickSwitchProfile(0, 1)}>
          Probar cambio ahora
        </button>
      </div>
      <div class="nxm-g2">
        <div class="nxm-set-row">
          <div class="nxm-set-txt">
            <b>Deslizar en el touchpad</b>
            <small>2 dedos izquierda o derecha cambia al siguiente perfil</small>
          </div>
          <button type="button" class="nxm-sw" class:on={nx.quickSwitch.swipeProfiles} aria-label="Alternar cambio rápido por touchpad" onclick={() => void saveQuickSwitch({ swipeProfiles: !nx.quickSwitch.swipeProfiles })}><i></i></button>
        </div>
        <div class="nxm-set-row">
          <div class="nxm-set-txt">
            <b>Botón Mute del DualSense</b>
            <small>Pulsación rápida alterna entre Perfil A y Perfil B</small>
          </div>
          <button type="button" class="nxm-sw" class:on={nx.quickSwitch.muteToggleEnabled} aria-label="Alternar cambio rápido con botón Mute" onclick={() => void saveQuickSwitch({ muteToggleEnabled: !nx.quickSwitch.muteToggleEnabled })}><i></i></button>
        </div>
      </div>
      <div class="nxm-g2">
        <label class="nxm-field">
          <span class="nxm-field-lbl"><span>Perfil A (botón Mute)</span></span>
          <select class="nxm-select" value={nx.quickSwitch.muteProfileA || 'Default'} onchange={(e) => void saveQuickSwitch({ muteProfileA: (e.target as HTMLSelectElement).value })}>
            {#each profileNames as name (name)}
              <option value={name}>{name}</option>
            {/each}
          </select>
        </label>
        <label class="nxm-field">
          <span class="nxm-field-lbl"><span>Perfil B (botón Mute)</span></span>
          <select class="nxm-select" value={nx.quickSwitch.muteProfileB || 'Visor-Lectura'} onchange={(e) => void saveQuickSwitch({ muteProfileB: (e.target as HTMLSelectElement).value })}>
            {#each profileNames as name (name)}
              <option value={name}>{name}</option>
            {/each}
          </select>
        </label>
      </div>
    </div>

    <div class="nxm-g2">
      <div class="nxm-card">
        <h3>Panel táctil</h3>
        <label class="nxm-field">
          <span class="nxm-field-lbl"><span>Modo de salida</span></span>
          <select class="nxm-select" value={tp.outMode} onchange={(e) => patchTuning((t) => { t.touchpad.outMode = (e.target as HTMLSelectElement).value; return t; })}>
            <option value="Mouse">Ratón</option>
            <option value="Controls">Controles (4 zonas)</option>
            <option value="MouseJoystick">Mouse Joystick</option>
            <option value="AbsoluteMouse">Ratón absoluto</option>
            <option value="Passthru">Nativo (Passthru)</option>
          </select>
        </label>
        <label class="nxm-field"><span class="nxm-field-lbl"><span>Sensibilidad cursor</span><b>{tp.sensitivity}</b></span><input type="range" class="nxm-slider" min="0" max="255" value={tp.sensitivity} oninput={(e) => patchTuning((t) => { t.touchpad.sensitivity = Number((e.target as HTMLInputElement).value); return t; })} /></label>
        <label class="nxm-field"><span class="nxm-field-lbl"><span>Sensibilidad de toque</span><b>{tp.tapSensitivity}</b></span><input type="range" class="nxm-slider" min="0" max="100" value={tp.tapSensitivity} oninput={(e) => patchTuning((t) => { t.touchpad.tapSensitivity = Number((e.target as HTMLInputElement).value); return t; })} /></label>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Trackball con inercia</b></div>
          <button type="button" class="nxm-sw" class:on={tp.trackballEnabled} aria-label="Trackball" onclick={() => patchTuning((t) => { t.touchpad.trackballEnabled = !t.touchpad.trackballEnabled; return t; })}><i></i></button>
        </div>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Doble toque</b></div>
          <button type="button" class="nxm-sw" class:on={tp.doubleTap} aria-label="Doble toque" onclick={() => patchTuning((t) => { t.touchpad.doubleTap = !t.touchpad.doubleTap; return t; })}><i></i></button>
        </div>
      </div>

      <div class="nxm-card">
        <h3>Giroscopio y movimiento</h3>
        <label class="nxm-field">
          <span class="nxm-field-lbl"><span>Modo de giroscopio</span></span>
          <select class="nxm-select" value={gy.outMode} onchange={(e) => patchTuning((t) => { t.gyro.outMode = (e.target as HTMLSelectElement).value; return t; })}>
            <option value="None">Apagado</option>
            <option value="Mouse">Ratón</option>
            <option value="Controls">Controles / Volante</option>
            <option value="MouseJoystick">Mouse Joystick</option>
            <option value="Passthru">Nativo (Passthru)</option>
          </select>
        </label>
        <label class="nxm-field"><span class="nxm-field-lbl"><span>Sensibilidad</span><b>{gy.sensitivity}</b></span><input type="range" class="nxm-slider" min="1" max="500" value={gy.sensitivity} oninput={(e) => patchTuning((t) => { t.gyro.sensitivity = Number((e.target as HTMLInputElement).value); return t; })} /></label>
        <label class="nxm-field"><span class="nxm-field-lbl"><span>Zona muerta del giroscopio</span><b>{gy.deadZone}</b></span><input type="range" class="nxm-slider" min="0" max="100" value={gy.deadZone} oninput={(e) => patchTuning((t) => { t.gyro.deadZone = Number((e.target as HTMLInputElement).value); return t; })} /></label>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Suavizado de pulso</b><small>Reduce el temblor fino al apuntar</small></div>
          <button type="button" class="nxm-sw" class:on={gy.smoothingEnabled} aria-label="Suavizado de pulso" onclick={() => patchTuning((t) => { t.gyro.smoothingEnabled = !t.gyro.smoothingEnabled; return t; })}><i></i></button>
        </div>
        <label class="nxm-field">
          <span class="nxm-field-lbl"><span>Filtro de suavizado</span></span>
          <select class="nxm-select" value={gy.smoothingMethod || 'OneEuro'} onchange={(e) => patchTuning((t) => { t.gyro.smoothingMethod = (e.target as HTMLSelectElement).value; return t; })}>
            <option value="OneEuro">OneEuro (recomendado)</option>
            <option value="WeightedAverage">Media ponderada</option>
            <option value="None">Sin filtro</option>
          </select>
        </label>
      </div>
    </div>

    <div class="nxm-card">
      <h3>Vibración y latencia</h3>
      <div class="nxm-g2">
        <label class="nxm-field"><span class="nxm-field-lbl"><span>Potencia de vibración</span><b>{adv.rumbleBoost}%</b></span><input type="range" class="nxm-slider" min="0" max="255" value={adv.rumbleBoost} oninput={(e) => patchTuning((t) => { t.advanced.rumbleBoost = Number((e.target as HTMLInputElement).value); return t; })} /></label>
        <label class="nxm-field"><span class="nxm-field-lbl"><span>Apagar tras inactividad BT</span><b>{adv.idleDisconnectTimeout} min</b></span><input type="range" class="nxm-slider" min="0" max="60" value={adv.idleDisconnectTimeout} oninput={(e) => patchTuning((t) => { t.advanced.idleDisconnectTimeout = Number((e.target as HTMLInputElement).value); return t; })} /></label>
      </div>
      <div class="nxm-g2">
        <label class="nxm-field">
          <span class="nxm-field-lbl"><span>Modo háptico DualSense</span></span>
          <select class="nxm-select" value={adv.dualSenseRumbleMode} onchange={(e) => patchTuning((t) => { t.advanced.dualSenseRumbleMode = (e.target as HTMLSelectElement).value; return t; })}>
            <option value="Accurate">Preciso (háptica real)</option>
            <option value="Legacy">Clásico</option>
            <option value="Disabled">Desactivado</option>
            <option value="Passthru">Nativo</option>
          </select>
        </label>
        <div class="nxm-set-row">
          <div class="nxm-set-txt"><b>Solo DirectInput</b><small>Sin crear mando virtual Xbox</small></div>
          <button type="button" class="nxm-sw" class:on={adv.dinputOnly} aria-label="Solo DirectInput" onclick={() => patchTuning((t) => { t.advanced.dinputOnly = !t.advanced.dinputOnly; return t; })}><i></i></button>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .nxe-psel { width: 210px; }
  .nxe-msel { width: 170px; }
  .nxe-save { align-self: flex-start; height: 40px; font-size: var(--t-m); }
  .nxe-svg { width: 100%; max-height: 236px; user-select: none; }
  .nxe-shell { fill: var(--face); stroke: var(--line-2); stroke-width: 2; }
  .nxe-touch { fill: color-mix(in srgb, var(--v1) 12%, var(--face)); stroke: var(--line-2); stroke-width: 1.5; }
  .nxe-spot { cursor: pointer; }
  .nxe-spot circle { fill: var(--glass-chip); stroke: var(--line-2); stroke-width: 1.8; transition: all var(--d-1) var(--e-soft); }
  .nxe-spot text { fill: var(--ink); font: 800 10px/1 var(--round); pointer-events: none; }
  .nxe-spot.mapped circle { stroke: var(--f1); stroke-width: 2; }
  .nxe-spot.sel circle { fill: var(--f1); stroke: var(--on); stroke-width: 2.5; }
  .nxe-spot.sel text { fill: var(--on); }
  .nxe-spot.pressed circle { fill: var(--warn); stroke: var(--on-warn); }
  .nxe-spot.pressed text { fill: var(--on-warn); }
  .nxe-list { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--s-2); max-height: 112px; overflow-y: auto; padding: 4px; }
  .nxe-item { justify-content: space-between; min-width: 0; overflow: hidden; }
  .nxe-item span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .nxe-seq { min-height: 52px; justify-content: center; }
</style>
