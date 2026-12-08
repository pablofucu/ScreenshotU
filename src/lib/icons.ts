// Glifos SVG portados del mockup aprobado.
export const RAINBOW = [
  { n: 'Rojo', c: '#E8384F', dark: false },
  { n: 'Naranja', c: '#F27A1A', dark: false },
  { n: 'Amarillo', c: '#F2B807', dark: true },
  { n: 'Verde', c: '#3BB54A', dark: false },
  { n: 'Azul Wii U', c: '#00A0D8', dark: false },
  { n: 'Añil', c: '#3F63E0', dark: false },
  { n: 'Violeta', c: '#9A4BD8', dark: false },
] as const;
export type Accent = { n: string; c: string; dark: boolean; v?: string };

/** Icono de trazo (§9 de la guía): rejilla 24, trazo 2, extremos redondos, color del texto (currentColor). */
export const ic = (d: string, attrs = '') =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"${attrs}>${d}</svg>`;

export const ICON: Record<string, string> = {
  pc:`<svg viewBox="0 0 120 120"><defs><linearGradient id="gw" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#e9eef5"/></linearGradient></defs><path fill="url(#gw)" fill-rule="evenodd" d="M20 18h66a8 8 0 0 1 8 8v42a8 8 0 0 1-8 8H20a8 8 0 0 1-8-8V26a8 8 0 0 1 8-8zm2 9v38h62V27z"/><path fill="url(#gw)" d="M46 76h14l3 12H43z"/><rect x="32" y="87" width="42" height="7" rx="3.5" fill="url(#gw)"/><path fill="url(#gw)" fill-rule="evenodd" d="M100 26h8a5 5 0 0 1 5 5v58a5 5 0 0 1-5 5h-8a5 5 0 0 1-5-5V31a5 5 0 0 1 5-5zm1 10v4h6v-4zm0 9v4h6v-4z"/><path d="M24 29h28l-28 22z" fill="#fff" opacity=".35"/></svg>`,
  switch:`<svg viewBox="0 0 120 120" fill="none" stroke="#fff" stroke-width="7" stroke-linejoin="round"><rect x="36" y="30" width="48" height="60" rx="5"/><path d="M36 30h-8a14 14 0 0 0-14 14v32a14 14 0 0 0 14 14h8z" fill="#fff"/><path d="M84 30h8a14 14 0 0 1 14 14v32a14 14 0 0 1-14 14h-8z"/><circle cx="25" cy="48" r="5" fill="#8b9" stroke="none" style="fill:var(--pc)"/><circle cx="95" cy="68" r="5" fill="#fff" stroke="none"/></svg>`,
  saga:`<svg viewBox="0 0 120 120" fill="none" stroke="#fff" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"><rect x="14" y="30" width="42" height="64" rx="8" transform="rotate(-12 35 62)"/><rect x="64" y="30" width="42" height="64" rx="8" transform="rotate(12 85 62)"/><rect x="39" y="22" width="42" height="68" rx="8" fill="#fff" fill-opacity=".25"/></svg>`,
  vn:`<svg viewBox="0 0 120 120" fill="none" stroke="#fff" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"><circle cx="60" cy="30" r="14" fill="#fff" stroke="none"/><path d="M34 62c4-12 14-17 26-17s22 5 26 17" fill="#fff" stroke="none"/><rect x="12" y="64" width="96" height="42" rx="10"/><rect x="20" y="56" width="34" height="14" rx="5" fill="#fff" stroke="none"/><path d="M26 84h50M26 96h32"/><path d="M92 92l6 6 6-6" stroke-width="5"/></svg>`,
  jvn:`<svg viewBox="0 0 120 120" fill="none" stroke="#fff" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"><path d="M60 34c-12-8-28-10-44-8v62c16-2 32 0 44 8 12-8 28-10 44-8V26c-16-2-32 0-44 8z"/><path d="M60 34v62"/><text x="38" y="74" text-anchor="middle" font-size="30" font-weight="800" fill="#fff" stroke="none" font-family="Yu Gothic UI,Meiryo,sans-serif">あ</text><path d="M72 52h20M72 64h20M72 76h14" stroke-width="5"/></svg>`,
  person:`${ic('<circle cx="12" cy="8" r="4"/><path d="M4.5 20.5c1-4.5 3.8-6.5 7.5-6.5s6.5 2 7.5 6.5"/>', ' width="34" height="34"')}`,
  search:`${ic('<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5"/>')}`,
  star:`${ic('<path d="M12 2.5l2.9 6.1 6.6.8-4.9 4.55 1.3 6.55L12 17.25 6.1 20.5l1.3-6.55L2.5 9.4l6.6-.8z"/>')}`,
  import:`${ic('<path d="M12 3v10.5M7.5 9l4.5 4.5L16.5 9"/><path d="M3.5 15v4a2 2 0 0 0 2 2h13a2 2 0 0 0 2-2v-4"/>')}`,
  gear:`${ic('<path d="M10 2h4l.6 2.8a7.5 7.5 0 0 1 2 1.15l2.7-.9 2 3.45-2.1 1.9a7.5 7.5 0 0 1 0 2.3l2.1 1.9-2 3.45-2.7-.9a7.5 7.5 0 0 1-2 1.15L14 22h-4l-.6-2.8a7.5 7.5 0 0 1-2-1.15l-2.7.9-2-3.45 2.1-1.9a7.5 7.5 0 0 1 0-2.3L2.7 9.4l2-3.45 2.7.9a7.5 7.5 0 0 1 2-1.15z"/><circle cx="12" cy="12" r="3.5"/>')}`,
  trash:`${ic('<path d="M4 6.5h16"/><path d="M9 6.5v-3h6v3"/><path d="M5.5 6.5l1 14h11l1-14"/><path d="M10 10v7M14 10v7"/>')}`,
  power:`${ic('<path d="M12 2.5v9"/><path d="M7 5.5a8 8 0 1 0 10 0"/>')}`,
  starY:`<svg viewBox="0 0 24 24"><path d="M12 2.5l2.9 6.1 6.6.8-4.9 4.55 1.3 6.55L12 17.25 6.1 20.5l1.3-6.55L2.5 9.4l6.6-.8z" fill="#F2B807" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/></svg>`,
  arrowR:`<svg viewBox="0 0 56 110"><path d="M8 6 L52 55 L8 104 Q2 108 2 100 V10 Q2 2 8 6z" fill="rgba(255,255,255,.96)" stroke="rgba(150,160,180,.6)" stroke-width="2"/></svg>`,
  arrowL:`<svg viewBox="0 0 56 110"><path d="M48 6 L4 55 L48 104 Q54 108 54 100 V10 Q54 2 48 6z" fill="rgba(255,255,255,.96)" stroke="rgba(150,160,180,.6)" stroke-width="2"/></svg>`,
  play:`${ic('<path d="M8 5.5v13a1 1 0 0 0 1.5.86l10.5-6.5a1 1 0 0 0 0-1.72L9.5 4.64A1 1 0 0 0 8 5.5z" fill="currentColor"/>')}`,
  reload:`${ic('<path d="M20 12a8 8 0 1 1-2.5-5.75"/><path d="M19 2.5V7h-4.5"/>')}`,
  folder:`${ic('<path d="M2.5 7A1.5 1.5 0 0 1 4 5.5h5l2.5 3H20A1.5 1.5 0 0 1 21.5 10v8.5A1.5 1.5 0 0 1 20 20H4a1.5 1.5 0 0 1-1.5-1.5z"/>')}`,
  plus:`${ic('<path d="M12 4.5v15M4.5 12h15"/>')}`,
  link:`${ic('<path d="M10 14a4 4 0 0 0 5.5 0l3.5-3.5a4 4 0 0 0-5.5-5.5L12 6.5M14 10a4 4 0 0 0-5.5 0L5 13.5a4 4 0 0 0 5.5 5.5l1.5-1.5"/>')}`,
  image:`${ic('<rect x="3" y="4.5" width="18" height="15" rx="2.5"/><circle cx="8.5" cy="10" r="1.5"/><path d="M4 18l5-4.5 3.5 3 3-2.5 5.5 4.5"/>')}`,
  eye:`${ic('<path d="M2 12s4-6.5 10-6.5S22 12 22 12s-4 6.5-10 6.5S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>')}`,
  eyeOff:`${ic('<path d="M2 12s4-6.5 10-6.5S22 12 22 12s-4 6.5-10 6.5S2 12 2 12z"/><path d="M4.5 4l15 16"/>')}`,
  palette:`${ic('<path d="M12 2.5a9.5 9.5 0 1 0 0 19c1.5 0 2-1 1.5-2s0-2.5 2-2.5H18c2 0 3.5-1.5 3.5-3.5C21.5 7 17 2.5 12 2.5z"/><circle cx="7.5" cy="11" r="1"/><circle cx="11" cy="7" r="1"/><circle cx="16" cy="7.5" r="1"/>')}`,
  move:`${ic('<path d="M3.5 12h15M13 6.5l5.5 5.5-5.5 5.5"/>')}`,
  check:`${ic('<path d="M5 12.5l4.5 4.5 9.5-10"/>')}`,
  calendar:`${ic('<rect x="3" y="4.5" width="18" height="16.5" rx="2.5"/><path d="M3 9.5h18M8 2.5v4M16 2.5v4"/><path d="M7.5 13.5h2M11 13.5h2M14.5 13.5h2M7.5 17h2M11 17h2"/>')}`,
  checks:`${ic('<path d="M2.5 12.5l4 4 7-8.5M12 16.5l2 2 7.5-9"/>')}`,
  pad:`${ic('<path d="M7 6h10a4.5 4.5 0 0 1 4.5 4.5V14a3.5 3.5 0 0 1-6 2.5L14 15h-4l-1.5 1.5a3.5 3.5 0 0 1-6-2.5v-3.5A4.5 4.5 0 0 1 7 6z"/><path d="M7.5 10v3M6 11.5h3"/>')}`,
  mouse:`${ic('<rect x="6" y="2.5" width="12" height="19" rx="6"/><path d="M12 6v4"/>')}`,
  key:`${ic('<rect x="2.5" y="6" width="19" height="12" rx="2.5"/><path d="M6 10h1M10 10h1M14 10h1M18 10h0M7.5 14h9"/>')}`,
  camera:`${ic('<path d="M3 7.5h4l1.5-2.5h7L17 7.5h4v12H3z"/><circle cx="12" cy="13" r="3.5"/>')}`,
  chevL:`${ic('<path d="M15 4l-8 8 8 8"/>')}`,
  phone:`${ic('<rect x="6.5" y="2" width="11" height="20" rx="2.5"/><path d="M10.5 18.5h3"/>')}`,
  chart:`${ic('<rect x="3.5" y="13" width="4" height="7.5" rx="1"/><rect x="10" y="8" width="4" height="12.5" rx="1"/><rect x="16.5" y="3.5" width="4" height="17" rx="1"/>')}`,
  chevR:`${ic('<path d="M9 4l8 8-8 8"/>')}`,
  trophy:`${ic('<path d="M8 4h8v5a4 4 0 0 1-8 0z"/><path d="M8 6H5a3 3 0 0 0 3 4M16 6h3a3 3 0 0 1-3 4M12 13v4M8 20h8M9 17h6"/>')}`,
  card:`${ic('<rect x="4" y="3.5" width="16" height="17" rx="2.5"/><path d="M8 8.5h8M8 12.5h8M8 16.5h5"/>')}`,
  collections:`${ic('<rect x="3.5" y="5" width="10" height="14" rx="2"/><path d="M13.5 7.5h5a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-5"/>')}`,
  book:`${ic('<path d="M4 5.5A2.5 2.5 0 0 1 6.5 3H20v16.5H6.5A2.5 2.5 0 0 0 4 21.5z"/><path d="M8 7.5h8M8 11.5h5"/>')}`,
  scale:`${ic('<rect x="3" y="5" width="18" height="14" rx="2.5"/><path d="M8.5 15.5h-2v-2M15.5 8.5h2v2M6.5 15.5l4-4M17.5 8.5l-4 4"/>')}`,
  fg:`${ic('<rect x="3" y="6" width="12" height="12" rx="2"/><path d="M9 6V4.5A1.5 1.5 0 0 1 10.5 3h9A1.5 1.5 0 0 1 21 4.5v9a1.5 1.5 0 0 1-1.5 1.5H15"/><path d="M7.5 12h3M9 10.5v3"/>')}`,
  sliders:`${ic('<path d="M4 7h4m4 0h8M4 12h9m4 0h3M4 17h5m4 0h7"/><circle cx="10" cy="7" r="2"/><circle cx="15" cy="12" r="2"/><circle cx="11" cy="17" r="2"/>')}`,
  album:`<svg viewBox="0 0 120 120" fill="none" stroke="#fff" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"><rect x="17" y="25" width="76" height="56" rx="10" transform="rotate(-9 55 53)" fill="#fff" fill-opacity=".22"/><rect x="20" y="34" width="84" height="62" rx="11" fill="#fff" fill-opacity=".14"/><circle cx="42" cy="54" r="7" fill="#fff" stroke="none"/><path d="M26 88l21-22 15 15 14-14 22 21" fill="#fff" fill-opacity=".28"/></svg>`,
  statsTile:`<svg viewBox="0 0 120 120" fill="none" stroke="#fff" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"><rect x="20" y="60" width="20" height="36" rx="6" fill="#fff" fill-opacity=".24"/><rect x="50" y="42" width="20" height="54" rx="6" fill="#fff" fill-opacity=".42"/><rect x="80" y="24" width="20" height="72" rx="6" fill="#fff" fill-opacity=".86"/><path d="M24 44l28-14 24-12" stroke-width="5.5"/><circle cx="90" cy="14" r="4" fill="#fff" stroke="none"/></svg>`,
  logros:`<svg viewBox="0 0 120 120" fill="none" stroke="#fff" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"><path d="M34 24h52v26c0 17-11 29-26 29S34 67 34 50z" fill="#fff" fill-opacity=".24"/><path d="M34 32H19c0 17 7 25 15 26M86 32h15c0 17-7 25-15 26"/><path d="M60 79v16M40 96h40"/><path d="M60 36l4.1 8.5 9.4 1.3-6.8 6.5 1.7 9.3L60 57.1l-8.4 4.5 1.7-9.3-6.8-6.5 9.4-1.3z" fill="#fff" stroke="none"/></svg>`,
};

/* Iconos de salida de audio (altavoz, auriculares, monitor) para la barra superior y Ajustes. */
export type AudioKind = 'speaker' | 'headphones' | 'monitor';
const AUDIO_PATHS: Record<AudioKind, string> = {
  speaker: '<path d="M4 9.5h3.5L12 6v12l-4.5-3.5H4z"/><path d="M15.5 8.5a4.5 4.5 0 0 1 0 7M18 6a8 8 0 0 1 0 12"/>',
  headphones: '<path d="M4 15v-3a8 8 0 0 1 16 0v3"/><rect x="3" y="14" width="4.5" height="6.5" rx="1.5"/><rect x="16.5" y="14" width="4.5" height="6.5" rx="1.5"/>',
  monitor: '<rect x="2.5" y="4.5" width="19" height="12.5" rx="2"/><path d="M8.5 20.5h7M12 17v3.5"/>',
};
export const audioSvg = (kind: AudioKind) => ic(AUDIO_PATHS[kind]);
/** Adivina el tipo de dispositivo por su nombre de Windows. */
export const audioKind = (name: string): AudioKind =>
  /auricular|headphone|headset|cascos|airpods|buds/i.test(name) ? 'headphones'
    : /hdmi|displayport|nvidia|amd high|monitor|ultragear|tv|display/i.test(name) ? 'monitor' : 'speaker';
ICON.speaker = audioSvg('speaker');

/** Iconos para ir dentro de un texto: miden 1em y heredan el color (clase .gi en app.css). */
const inl = (d: string, fill = false) =>
  `<svg class="gi" viewBox="0 0 24 24" width="1em" height="1em" ${fill ? 'fill="currentColor" stroke="none"' : 'fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"'} aria-hidden="true">${d}</svg>`;
export const GLYPH = {
  close: inl('<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>'),
  check: inl('<path d="M5 12.5l4.5 4.5 9.5-10"/>'),
  users: inl('<circle cx="9" cy="7.5" r="3.5"/><path d="M2.5 20c.8-3.2 3.1-5 6.5-5s5.7 1.8 6.5 5M16 4.5a3.2 3.2 0 0 1 0 6.2M17.8 15c1.8.6 3.1 2.1 3.7 5"/>'),
  star: inl('<path d="M12 2.5l2.9 6.1 6.6.8-4.9 4.55 1.3 6.55L12 17.25 6.1 20.5l1.3-6.55L2.5 9.4l6.6-.8z"/>', true),
  heart: inl('<path d="M12 21s-8.5-5.2-8.5-11.2A4.8 4.8 0 0 1 12 7a4.8 4.8 0 0 1 8.5 2.8C20.5 15.8 12 21 12 21z"/>', true),
  note: inl('<path d="M9.5 18V5.5l9.5-2V16"/><circle cx="7" cy="18" r="2.5"/><circle cx="16.5" cy="16" r="2.5"/>'),
  dpad: inl('<path d="M9 2.5h6v6.5h6.5v6H15v6.5H9V15H2.5V9H9z"/>', true),
};
/** n estrellas rellenas seguidas (nota de 1 a 5). */
export const stars = (n: number) => GLYPH.star.repeat(Math.max(0, Math.min(5, n)));

/** Iconos de las filas de Ajustes (§9: rejilla 24, trazo 2). Se pintan con `ic(SET_ICON[k])`. */
export const SET_ICON: Record<string, string> = {
  speaker: '<path d="M4 9.5h3.5L12 6v12l-4.5-3.5H4z"/><path d="M15.5 8.5a4.5 4.5 0 0 1 0 7M18 6a8 8 0 0 1 0 12"/>',
  expand: '<path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/>',
  monitor: '<rect x="2.5" y="4.5" width="19" height="12.5" rx="2"/><path d="M8.5 20.5h7M12 17v3.5"/>',
  cursor: '<path d="M5 3.5l13 7-5.5 1.5L10 17.5z"/><path d="M12.5 12l5 6"/>',
  headphones: '<path d="M4 15v-3a8 8 0 0 1 16 0v3"/><rect x="3" y="14" width="4.5" height="6.5" rx="1.5"/><rect x="16.5" y="14" width="4.5" height="6.5" rx="1.5"/>',
  pad: '<path d="M7 6h10a4.5 4.5 0 0 1 4.5 4.5V14a3.5 3.5 0 0 1-6 2.5L14 15h-4l-1.5 1.5a3.5 3.5 0 0 1-6-2.5v-3.5A4.5 4.5 0 0 1 7 6z"/><path d="M7.5 10v3M6 11.5h3M16 10.5h.01M17.5 12.5h.01"/>',
  key: '<rect x="2.5" y="6" width="19" height="12" rx="2.5"/><path d="M6 10h1M10 10h1M14 10h1M17.5 10h.5M7.5 14h9"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2M12 19.5v2M4.6 4.6l1.4 1.4M18 18l1.4 1.4M2.5 12h2M19.5 12h2M4.6 19.4L6 18M18 6l1.4-1.4"/>',
  moon: '<path d="M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z"/>',
  spark: '<path d="M12 3v4M12 17v4M3 12h4M17 12h4M6 6l2.5 2.5M15.5 15.5L18 18M6 18l2.5-2.5M15.5 8.5L18 6"/>',
  fg: '<rect x="3" y="6" width="12" height="12" rx="2"/><path d="M9 6V4.5A1.5 1.5 0 0 1 10.5 3h9A1.5 1.5 0 0 1 21 4.5v9a1.5 1.5 0 0 1-1.5 1.5H15"/><path d="M7.5 12h3M9 10.5v3"/>',
  trophy: '<path d="M8 4h8v5a4 4 0 0 1-8 0zM8 6H5a3 3 0 0 0 3 4M16 6h3a3 3 0 0 1-3 4M12 13v4M8 20.5h8M9 17h6"/>',
  grid: '<rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="4" width="7" height="7" rx="1.5"/><rect x="4" y="13" width="7" height="7" rx="1.5"/><rect x="13" y="13" width="7" height="7" rx="1.5"/>',
  image: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3 16l5-5 4 4 3-3 6 6"/><circle cx="15.5" cy="9" r="1.2"/>',
  sort: '<path d="M7 4v16M3.5 16.5L7 20l3.5-3.5M17 20V4M13.5 7.5L17 4l3.5 3.5"/>',
  layers: '<path d="M12 3.5l9 5-9 5-9-5zM3 13l9 5 9-5"/>',
  lock: '<rect x="5" y="11" width="14" height="9.5" rx="2"/><path d="M8 11V7.5a4 4 0 0 1 8 0V11"/>',
  download: '<path d="M12 3.5v11M7.5 10l4.5 4.5 4.5-4.5M4.5 19.5h15"/>',
  reload: '<path d="M20 11a8 8 0 1 0-2.3 5.7M20 4.5V11h-6.5"/>',
  mouse: '<rect x="6" y="2.5" width="12" height="19" rx="6"/><path d="M12 6v4"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
  pause: '<rect x="6.5" y="5" width="3.5" height="14" rx="1"/><rect x="14" y="5" width="3.5" height="14" rx="1"/>',
  eye: '<path d="M2 12s3.6-6.5 10-6.5S22 12 22 12s-3.6 6.5-10 6.5S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>',
  eyeOff: '<path d="M3 3l18 18M10.6 6.1A9.7 9.7 0 0 1 12 6c6 0 10 6 10 6a17 17 0 0 1-3.2 3.8M6.6 6.6C3.8 8.4 2 12 2 12s4 6 10 6a9.6 9.6 0 0 0 5.4-1.6"/>',
  rumble: '<rect x="8" y="4" width="8" height="16" rx="2"/><path d="M4.5 8.5v7M19.5 8.5v7"/>',
  camera: '<path d="M3 7.5h4l1.5-2.5h7L17 7.5h4v12H3z"/><circle cx="12" cy="13" r="3.5"/>',
  folder: '<path d="M2.5 7A1.5 1.5 0 0 1 4 5.5h5l2.5 3H20A1.5 1.5 0 0 1 21.5 10v8.5A1.5 1.5 0 0 1 20 20H4a1.5 1.5 0 0 1-1.5-1.5z"/>',
  pc: '<rect x="2.5" y="4" width="19" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>',
  wifi: '<path d="M2.5 9a14 14 0 0 1 19 0M5.5 12.5a9.5 9.5 0 0 1 13 0M8.5 16a5 5 0 0 1 7 0M12 19.5h.01"/>',
  tablet: '<rect x="3.5" y="3" width="17" height="18" rx="2.5"/><path d="M11 17.5h2"/>',
  pencil: '<path d="M4 20l1-4.5L16 4.5a2.1 2.1 0 0 1 3 3L8 18.5zM14 6.5l3 3"/>',
  trash: '<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  plug: '<path d="M9 3v5M15 3v5M6.5 8h11v3a5.5 5.5 0 0 1-11 0zM12 16.5V21"/>',
  play: '<path d="M7 4.5v15l12.5-7.5z"/>',
  link: '<path d="M10 14a4 4 0 0 0 5.5 0l3.5-3.5a4 4 0 0 0-5.5-5.5L12 6.5M14 10a4 4 0 0 0-5.5 0L5 13.5a4 4 0 0 0 5.5 5.5l1.5-1.5"/>',
  power: '<path d="M12 3v8M6.5 6.5a8 8 0 1 0 11 0"/>',
  close: '<path d="M6 6l12 12M18 6L6 18"/>',
  minimize: '<path d="M5 18.5h14"/>',
  save: '<path d="M5 3.5h11l3.5 3.5v12a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 19V5A1.5 1.5 0 0 1 5 3.5zM7.5 3.5V8h8V3.5M7.5 20.5V14h9v6.5"/>',
  shield: '<path d="M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z"/>',
  history: '<path d="M4 12a8 8 0 1 0 2.3-5.7M4 4.5V9h4.5M12 8v4.5l3 2"/>',
  target: '<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="4.5"/><circle cx="12" cy="12" r=".8"/>',
  chip: '<rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9.5 9.5h5v5h-5zM9 2.5v3M15 2.5v3M9 18.5v3M15 18.5v3M2.5 9h3M2.5 15h3M18.5 9h3M18.5 15h3"/>',
  checks: '<path d="M2.5 12.5l4 4 7-8.5M12 16.5l2 2 7.5-9"/>',
  cards: '<rect x="3" y="7" width="13" height="13" rx="2"/><path d="M7 7V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-3"/>',
  note: '<path d="M6 3.5h9l4 4V19a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 5 19V5A1.5 1.5 0 0 1 6.5 3.5M14.5 3.5V8h4.5M8.5 12.5h7M8.5 16h5"/>',
  palette: '<path d="M12 2.5a9.5 9.5 0 1 0 0 19c1.5 0 2-1 1.5-2s0-2.5 2-2.5H18c2 0 3.5-1.5 3.5-3.5C21.5 7 17 2.5 12 2.5z"/><path d="M7.5 11h.01M11 7h.01M16 8h.01"/>',
  mic: '<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/>',
  book: '<path d="M4 5h6a2 2 0 0 1 2 2v12a2 2 0 0 0-2-2H4zM20 5h-6a2 2 0 0 0-2 2v12a2 2 0 0 1 2-2h6z"/>',
  bell: '<path d="M6 16v-5a6 6 0 0 1 12 0v5l2 2H4zM10 20.5a2 2 0 0 0 4 0"/>',
  calendar: '<rect x="3.5" y="5" width="17" height="15.5" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/>',
  move: '<path d="M4 12h15M14 7l5 5-5 5"/>',
  user: '<circle cx="12" cy="8" r="4"/><path d="M4 21c1-4 4-6 8-6s7 2 8 6"/>',
  album: '<rect x="3" y="3" width="18" height="18" rx="3"/><path d="M3 15l5-4 4 3 3-2 6 4"/><circle cx="15.5" cy="8.5" r="1.5"/>',
  tray: '<path d="M3.5 13h5l1.5 3h4l1.5-3h5M5.5 5h13l2 8v6.5h-17V13z"/>',
  sliders: '<path d="M4 7h4m4 0h8M4 12h9m4 0h3M4 17h5m4 0h7"/><circle cx="10" cy="7" r="2"/><circle cx="15" cy="12" r="2"/><circle cx="11" cy="17" r="2"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v6M12 7.5h.01"/>',
  list: '<path d="M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01"/>',
  console: '<path d="M9 3H6.5A3.5 3.5 0 0 0 3 6.5v11A3.5 3.5 0 0 0 6.5 21H9zM15 3h2.5A3.5 3.5 0 0 1 21 6.5v11a3.5 3.5 0 0 1-3.5 3.5H15zM9 3h6v18H9"/><path d="M6 8.5h.01M18 15.5h.01"/>',
  chevL: '<path d="M15 6l-6 6 6 6"/>',
  chevR: '<path d="M9 6l6 6-6 6"/>',
};
