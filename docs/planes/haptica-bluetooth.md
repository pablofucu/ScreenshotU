# Háptica HD Bluetooth para DualSense (`visor-haptics`)

Plan para sustituir el procesador simple de 1 polo de `VisorNexusEngine` ([AudioHapticsProcessor.cs](../../sidecar/visor-nexus/DS4Core/DS4Control/AudioHapticsProcessor.cs)) por un motor DSP en Rust sin GC (`visor-haptics`) con mezcla de *rumble* clásico y soporte futuro para modo nativo sin sidecar.

## Decisiones cerradas

- **Mando objetivo:** Sony DualSense (y DualSense Edge) conectado por **Bluetooth Classic**.
- **Convivencia con Visor:** Cuando `VisorNexusEngine` está activo, se conserva su transporte BT probado (`0x36` con portadora Opus de silencio en `DualSenseDevice.cs` + `ProcessLoopbackWaveCapture` en `AudioHapticsService.cs`) y el motor Rust actúa como procesador DSP vía C ABI (`visor_haptics.dll`), evitando colisiones HID.
- **Vibración normal (rumble):** `VisorNexusEngine` intercepta `(heavy, light)` y se lo entrega al motor Rust, que lo sintetiza como onda háptica y lo mezcla antes del limitador/LPF 260 Hz (modos: *Mezcla*, *Solo Audio-a-Háptica*, *Solo rumble normal*).
- **Tecnología DSP:** Crate Rust `src-tauri/visor-haptics` (compilado como `rlib` + `cdylib` `visor_haptics.dll`), sin asignaciones en heap en la ruta RT, estado `f64` en biquads y guarda FTZ/DAZ en x86_64.

## Fases

### Fase 1 — Núcleo DSP Rust + Integración en `VisorNexusEngine`
1. **Crate `src-tauri/visor-haptics`** (miembro del workspace en `src-tauri/Cargo.toml`):
   - Preprocesado: HPF LR4 30 Hz + AGC lento ($\tau = 4\text{ s}$).
   - **Rama A (Subgraves):** LR4 35–140 Hz + LFE opcional + PCEN adaptativo + subarmónico (divisor de octava 100–200 Hz → 42–105 Hz).
   - **Sintetizador de rumble clásico:** mezcla `(heavy, light)` como ondas limpias (~58 Hz y ~148 Hz) para no perder la vibración del juego.
   - **Etapa maestra (orden estricto):** EQ inversa VCA Foster Electric (`-4.5 dB @ 68 Hz`, `+2.0 dB @ 175 Hz`) → Limitador estéreo enlazado (`T=0.75`) → Soft Clipper $C^1$ (`T=0.80`, `C=0.952`) → LPF Post-Clipper LR4 260 Hz.
   - **Etapa Bluetooth HD:** Decimador FIR Hann 32-tap (16:1, 48 kHz → 3 kHz) → TPDF Dither + *Error-Feedback Noise Shaper* 2.º orden $(1 - 0.85 z^{-1})^2$ → `i8 [-127, 127]` → Máquina DTX (Activo / Hold / Zero-Flush 2 paquetes / Idle).
   - **C ABI (`visor_haptics.dll`):** creación, destrucción, parámetros en caliente, inyección de rumble `(heavy, light)`, procesado de bloque 512→32 y procesado de chunks con remuestreo/acumulación interna.
2. **Pruebas automatizadas (`cargo test -p visor-haptics`):**
   - SNR en banda 30–260 Hz de senoide 120 Hz @ -24 dBFS: mejora $\ge +14\text{ dB}$ con TPDF + Noise Shaper frente a redondeo bruto, y 0 desbordes a 0 dBFS.
   - DTX + *Zero-Flush* exacto (2 paquetes de ceros tras `hold` y 0 paquetes en silencio).
   - Rechazo de armónicos > 350 Hz tras el LPF post-clipper.
   - Sintetizador de rumble y prueba de C ABI.
3. **Integración en `VisorNexusEngine`:**
   - Wrapper P/Invoke (`NativeHapticsDsp.cs`) con carga segura de `visor_haptics.dll` y *fallback* automático al `AudioHapticsProcessor` clásico si la DLL no existe.
   - Conexión en `AudioHapticsService.cs` (alimentando el bloque 48 kHz al DSP Rust, pasando `(heavy, light)` del mando cuando esté en modo mezcla y entregando los 32 frames `int8 @ 3 kHz` a `DualSenseDevice.WriteBluetoothHapticsSamples`).
   - Copia automática de `visor_haptics.dll` junto a `VisorNexusEngine` en compilación/empaquetado.

### Fase 2 — Impactos, Texturas y Perfiles
- Rama B (*Pitch Matching* con FFT 512 @ 48 kHz + resonador modal acoplado con *pitch-drop*).
- Rama C (vocoder de ruido rosa Paul Kellet 1–6 kHz) y control anti-fatiga RMS 4 s.
- Perfiles JSON por juego + selector de modo (*Mezcla / Audio / Normal*) en `QuickMenu` y Ajustes.

### Fase 3 — Sidechain Completo y Modo Nativo sin Nexus
- Diezmado 3:1 (16 kHz) + FFT 1024 + HPSS causal (anti-música) + Micro-VAD CPU (*ducking* vocal).
- Transporte BT HID `0x05`/`0x31`/`0x32` + pacer QPC `10.6667 ms` + WASAPI Process Loopback en `src-tauri` para cuando `VisorNexusEngine` no esté activo.

## Auditoría post-v3.3.0 y mejoras pendientes (para hablar)

Hallazgos tras revisar la v3.3.0 (`5150ada`) y objetivos acordados para una revisión posterior:

### Fallos y desconexiones detectados en v3.3.0
1. **Tarjetas rápidas de «Sensaciones» mal mapeadas (`src/lib/nexus.svelte.ts` vs `NativeHapticsDsp.cs`):**
   - «Disparos» envía `bassFocus: 'Deep'` (preset 3 = *Cinematográfico / Suave*, impactos `0.70`) en vez de `'Punchy'` (preset 1 = *Acción / Shooter*, impactos `1.25`).
   - «Conducción» envía `bassFocus: 'Balanced'` (preset 0) en vez de `'Wide'` (preset 2 = *Carreras / Texturas*).
   - La opción `'Low'` (*Suave (clásico)*) de `NexusSensationsLab.svelte` y el perfil `competitive` no existe en el enum C# `AudioHapticsBassFocus`, así que el sidecar la ignora en silencio.
2. **Ganancia del preset Cinematográfico sobrescrita (`NativeHapticsDsp.cs`):** `preset_config(3)` fija `master_gain = 0.85`, pero C# lo pisa inmediatamente con `(GainPercent / 100) * responseGain`.
3. **Ganancia automática por juego demasiado baja para el nuevo DSP (`40 %` Switch / `58 %` PC):** al eliminar música y voces (HPSS + ducking vocal) y comprimir con AGC/anti-fatiga, con 40–58 % puede sentirse mucho más discreto que el filtro antiguo; conviene recalibrar los valores por defecto o escalar la curva.
4. **Sin visibilidad del motor activo ni de fallos silenciosos:** `NativeHapticsDsp.TryCreate()` cae al procesador C# antiguo en silencio si `visor_haptics.dll` falla, sin log ni indicador en la interfaz.
5. **Parámetros nuevos no expuestos:** anti-música (HPSS `0.65`), reducción de voces (`0.70`), anti-fatiga, `Response`/`Attack`/`Release` y balance de impactos/texturas no tienen controles accesibles ni se entienden desde la UI.
6. **Modo Bluetooth nativo sin sidecar (`src-tauri/src/bt_haptics.rs`) sin conectar:** los comandos Tauri (`bt_haptics_start/stop/status/test_pattern`) están registrados en `lib.rs`, pero nada en `src/` los invoca todavía.

### Dirección futura de interfaz (simplificación)
- **Simplificar los menús y unificar todo lo de vibración háptica en un mismo sitio**, preferiblemente centrado en el **menú de juego** (*Ajustes del juego › Mando* y acceso coherente desde *Menú rápido* durante la partida), evitando repartir controles entre Ajustes globales, Sensaciones (desplegable avanzado oculto), Menú rápido y ficha del juego.
- **Lenguaje claro y fácil de entender:** pocos controles comprensibles (activar/modo Mezcla vs Solo audio, perfil táctil claro con efecto real, intensidad bien calibrada y, si aplica, filtro de música/voces o detalle de impactos) en vez de duplicar porcentajes y ajustes técnicos ocultos.
