// Lógica compartida de los anillos de las metas diarias: las caras de la ficha de Inicio (ReadRings) y la pantalla
// completa de racha (Streak). Cada una conserva su aspecto y sus animaciones; aquí vive lo común: las pistas
// (anillos de las metas activas `keys`), la geometría de los anillos, qué racha está «pendiente de encender»,
// el color de las casillas del mapa y el esqueleto de la animación «la racha se enciende».
import { onDestroy, onMount, tick } from 'svelte';
import { app } from './store.svelte';
import { GOAL_COL, goalHistOf, goalLit, goalMin, goalTrack, localDay, markGoalLit, type GoalKey, type GoalTrack } from './readgoals';
import { blip } from './sound';
import { haptic } from './haptics';
import { playPadSpeaker } from './padSpeaker';

export * from './readfmt';

export interface ReadRingsOpts {
  /** Semanas del mapa; sin valor, el de por defecto de `goalTrack` (MAP_WEEKS). */
  weeks?: number;
  /** Diámetro del conjunto de anillos y grosor de cada uno. */
  size: number;
  stroke: number;
  /** Separación entre anillos, en múltiplos del grosor. */
  gap: number;
  /** Color de una casilla del mapa sin lectura. */
  empty: string;
  /** Metas que dibuja (por defecto, todas las activas). */
  keys?: () => GoalKey[];
  /** Grosor y separación según el número de anillos (por defecto, los fijos). */
  strokeFor?: (n: number) => { stroke: number; gap: number };
}

/** Cómo se anima el número de la racha al encenderse (lo único que cambia entre pantallas). */
export interface LightSpec {
  /** Selector de la medalla dentro de `root` y del número dentro de la medalla. */
  box: string;
  num: string;
  /** Animación de salida del número viejo. */
  out: Keyframe[];
  outOpts: KeyframeAnimationOptions;
  /** Si devuelve true no se anima: la racha se enciende de golpe. */
  skip?: () => boolean;
  /** Animaciones de entrada del número nuevo y del resto de la medalla. */
  enter: (box: HTMLElement, num: HTMLElement) => void;
}

/** Debe llamarse durante la inicialización de un componente (usa onMount/onDestroy). */
export function createReadRings(o: ReadRingsOpts) {
  const now = $derived(app.now.getTime());
  const today = $derived(localDay(now));
  const goalOf = (k: GoalKey) => goalMin(app.config, k);
  const tracks = $derived(
    (o.keys?.() ?? app.goalKeys)
      .filter((k) => app.goalKeys.includes(k))
      .map((k) => goalTrack(k, goalOf(k), app.lib.platforms, app.playing, now, o.weeks, goalHistOf(app.config, k))),
  );
  const sg = $derived(o.strokeFor?.(tracks.length) ?? { stroke: o.stroke, gap: o.gap });
  const rings = $derived(tracks.map((t, i) => {
    const { stroke, gap } = sg;
    const r = o.size / 2 - stroke / 2 - 1 - i * stroke * gap;
    return { t, r, C: 2 * Math.PI * r };
  }));

  // Racha ya celebrada (día local) por anillo: se guarda para no repetirla al volver a la pantalla.
  let lit = $state<Partial<Record<GoalKey, number>>>({});
  /** Meta cumplida hoy cuya racha aún no se ha «encendido»: se enseña el día anterior hasta la animación. */
  const pending = (t: GoalTrack) => t.done && lit[t.key] !== today && !goalLit(t.key, today);
  const shown = (t: GoalTrack) => (pending(t) ? t.streak - 1 : t.streak);

  /** Degradado continuo: de muy pálido (poco leído) a tono medio al cumplir la meta (60 %), y de ahí a color pleno a 2× la meta; más allá se oscurece hacia el negro (hasta 8× la meta). */
  function cellBg(t: GoalTrack, r: number, isToday: boolean) {
    if (isToday && pending(t)) r = Math.min(r, 0.6);
    if (!(r > 0)) return o.empty;
    const c = GOAL_COL[t.key].c;
    if (r > 2) return `color-mix(in srgb, ${c} ${(100 - 50 * Math.min(1, (r - 2) / 6)).toFixed(1)}%, black)`;
    const p = r < 1 ? 15 + 45 * r : 60 + 40 * (r - 1);
    return `color-mix(in srgb, ${c} ${p.toFixed(1)}%, transparent)`;
  }

  // Entrada: los anillos se dibujan al montar (dos fotogramas después, para que la transición arranque).
  let drawn = $state(false);
  let mountedAt = 0;
  let dead = false;
  const timers: ReturnType<typeof setTimeout>[] = [];
  onMount(() => {
    mountedAt = Date.now();
    requestAnimationFrame(() => requestAnimationFrame(() => (drawn = true)));
  });
  onDestroy(() => { dead = true; timers.forEach(clearTimeout); });

  /** «La racha se enciende»: gira el número y la medalla; `spec.enter` pone el resto de animaciones. */
  function light(k: GoalKey, root: HTMLElement | undefined, spec: LightSpec) {
    if (dead) return;
    const day = today;
    const done = () => {
      lit[k] = day;
      markGoalLit(k, day);
    };
    const box = root?.querySelector<HTMLElement>(spec.box.replace('{k}', k));
    const num = box?.querySelector<HTMLElement>(spec.num);
    if (!box || !num || spec.skip?.()) { done(); return; }
    num.animate(spec.out, spec.outOpts).onfinish = async () => {
      if (dead) return;
      done();
      await tick();
      if (dead || !box.isConnected) return;
      num.getAnimations().forEach((a) => a.cancel());
      spec.enter(box, num);
      haptic.goal();
      playPadSpeaker('goal');
      blip(1320);
      timers.push(setTimeout(() => { if (!dead) blip(1760); }, 110));
    };
  }

  return {
    get now() { return now; },
    get today() { return today; },
    get tracks() { return tracks; },
    get rings() { return rings; },
    get stroke() { return sg.stroke; },
    get drawn() { return drawn; },
    get mountedAt() { return mountedAt; },
    timers,
    goalOf,
    pending,
    shown,
    cellBg,
    light,
  };
}
