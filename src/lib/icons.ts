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
  pc:`<svg viewBox="0 0 120 120" fill="none"><defs><clipPath id="ic-pc-scr"><rect x="17" y="30" width="52" height="36" rx="3"/></clipPath></defs><g class="pc-mon"><path fill="#fff" fill-rule="evenodd" d="M20 23H66a10 10 0 0 1 10 10v30a10 10 0 0 1-10 10H20a10 10 0 0 1-10-10V33a10 10 0 0 1 10-10ZM20 30a3 3 0 0 0-3 3v30a3 3 0 0 0 3 3h46a3 3 0 0 0 3-3V33a3 3 0 0 0-3-3Z"/><g clip-path="url(#ic-pc-scr)"><g class="pc-glare"><path fill="#fff" opacity=".32" d="M33 30h13L34 66H21Z"/><path fill="#fff" opacity=".16" d="M51 30h5L44 66h-5Z"/></g></g></g><path class="pc-stand" fill="#fff" d="M37 72H49V86.5a3.5 3.5 0 0 0 3.5 3.5H59.5a3.5 3.5 0 0 1 0 7H26.5a3.5 3.5 0 0 1 0-7H33.5a3.5 3.5 0 0 0 3.5-3.5Z"/><g class="pc-tower"><path fill="#fff" fill-rule="evenodd" d="M90 23h12a8 8 0 0 1 8 8v58a8 8 0 0 1-8 8H90a8 8 0 0 1-8-8V31a8 8 0 0 1 8-8ZM90.2 33h11.6a2.2 2.2 0 0 1 0 4.4H90.2a2.2 2.2 0 0 1 0-4.4ZM90.2 42.6h11.6a2.2 2.2 0 0 1 0 4.4H90.2a2.2 2.2 0 0 1 0-4.4ZM96 76.8a4.2 4.2 0 1 0 0 8.4a4.2 4.2 0 1 0 0-8.4Z"/><circle class="pc-led" cx="96" cy="81" r="3.4" fill="#fff"/></g></svg>`,
  switch:`<svg viewBox="0 0 120 120" fill="none"><g class="sw-l"><path fill="#fff" fill-rule="evenodd" d="M38 16H55a3 3 0 0 1 3 3v82a3 3 0 0 1-3 3H38a22 22 0 0 1-22-22V38a22 22 0 0 1 22-22ZM38 24a14 14 0 0 0-14 14v44a14 14 0 0 0 14 14h10.5a1.5 1.5 0 0 0 1.5-1.5v-69a1.5 1.5 0 0 0-1.5-1.5Z"/><circle class="sw-stick" cx="37" cy="44" r="7.8" fill="#fff"/></g><g class="sw-r"><path fill="#fff" fill-rule="evenodd" d="M69 16H82a22 22 0 0 1 22 22v44a22 22 0 0 1-22 22H69a3 3 0 0 1-3-3V19a3 3 0 0 1 3-3ZM85 58.8a8.2 8.2 0 1 0 0 16.4a8.2 8.2 0 1 0 0-16.4Z"/></g></svg>`,
  saga:`<svg viewBox="0 0 120 120" fill="none" stroke="#fff" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"><rect x="14" y="30" width="42" height="64" rx="8" transform="rotate(-12 35 62)"/><rect x="64" y="30" width="42" height="64" rx="8" transform="rotate(12 85 62)"/><rect x="39" y="22" width="42" height="68" rx="8" fill="#fff" fill-opacity=".25"/></svg>`,
  vn:`<svg viewBox="0 0 120 120" fill="none"><defs><clipPath id="ic-vn-pop"><rect x="-12" y="-20" width="144" height="100.5"/></clipPath></defs><path fill="#fff" opacity=".24" d="M13.5 81.5h93V96a6.5 6.5 0 0 1-6.5 6.5H20a6.5 6.5 0 0 1-6.5-6.5Z"/><g clip-path="url(#ic-vn-pop)"><g class="vn-saber"><g transform="translate(4.8 4.8) scale(1.05)"><g transform="translate(59.5 19.5) rotate(16.5)"><path fill="#fff" fill-rule="evenodd" d="M-15.5 1.5L-15.2-9.8Q-13.5-8.2-13.2-5.5C-12.8-3-11.6-1.8-10.2-1.8C-8.2-1.8-7-4.2-6.5-7.5Q-8.5-8.5-7.2-10.2Q-6.2-10-6-9.5Q-6.2-12-5.2-13.4Q-4.2-12-4.4-9.5Q-4.2-10-3.2-10.2Q-1.9-8.5-3.9-7.5C-3.4-4.2-2-1.5 0-1.5C2-1.5 3.4-4.2 3.9-7.5Q1.9-8.5 3.2-10.2Q4.2-10 4.4-9.5Q4.2-12 5.2-13.4Q6.2-12 6-9.5Q6.2-10 7.2-10.2Q8.5-8.5 6.5-7.5C7-4.2 8.2-1.8 10.2-1.8C11.8-1.8 13-3.2 13.8-6.2L15.6-5.4L15.5 1.5Q0 8.5-15.5 1.5ZM0 .1L1.6 1.8L0 3.5L-1.6 1.8ZM-9.5 0L-8.4 1.2L-9.5 2.4L-10.6 1.2ZM9.5 .2a1 1 0 1 0 0 2a1 1 0 1 0 0-2Z"/></g><path fill="#fff" d="M68.2 17.2C73.5 9.5 87.8 11.5 87.8 27.5C85.5 17 76 14 69.8 18.2Z"/><path fill="#fff" d="M36 19C26.5 20.5 21 28.5 21 36.5C21 41.5 22.5 45 24.5 47.5C23 41 24 33 27 27.5C29.5 23 32.5 20.5 36 19Z"/><path fill="#fff" d="M26.2 51.5C22.5 53 18.8 55.8 17.5 58.8C17.2 60.5 20.5 64.2 22.8 64.5C24 64.6 25 63.2 25.5 62C23.5 63.5 22 63.2 22.5 61C23.2 58.5 25.5 56 27.6 54Z"/><path fill="#fff" d="M29 55.5L24 69.8Q26.8 69.2 29.2 69.5L29.5 56.5Z"/><path fill="#fff" d="M43.2 18.5Q59.5 31.5 76.5 27.2C83 34.5 85 43.5 81.8 53.2C82.4 48.5 81.8 45.5 81 43C80.5 49 78 53.2 73.8 55.5C76 48 76 41 73.8 33.8C72.5 43.5 69.5 48.5 65.2 52C61.2 46.5 59.2 40.5 58.8 32.2C55.5 39.5 51.2 43.8 46 45.8C46.2 40.5 47.2 35.5 48.8 30.8C44.8 37.5 43.5 47 45.8 56.5C48.2 63 50 68.5 50.5 74H45.8C42.8 68.2 39.8 62.5 38 56.5C38.2 63.2 39.8 69 42.5 74C36.2 67.2 33.8 57.5 34.5 46.5C35.2 38.5 37.5 31.5 40.8 26.2C36 32 33.2 40.5 32.8 51L33 57.5C27.5 52.5 25.5 45.5 25.5 38.8Q28 43.2 31.5 45.2Q27.5 41.2 25.8 36.2C27 28.5 34 21.5 43.2 18.5Z"/><path fill="#fff" d="M46.2 47.6C51.5 45.8 55.2 42.2 57.8 37.2C59.2 44.5 61.5 49.8 65.2 54C69.8 50.8 72.5 46.8 74 42C74.2 55.5 69.5 67.5 58.8 72.5C51.2 70 47 59.8 46.2 47.6Z"/><path fill="#fff" d="M78.5 54.5C83.2 62 86.2 68.5 86 74H77.2C75.2 70.5 73 67 71.2 64.2C73.5 60.5 76 57.5 78.5 54.5Z"/><path fill="#fff" d="M19.5 74C23.5 71.2 28.5 70.5 34.5 71.5C36.8 72.2 38.5 73 40 74Z"/><path fill="#fff" d="M61.5 72.5L64.5 71.2C68 71.8 70.8 72.8 72.8 74H63Z"/></g></g></g><rect x="13" y="80.5" width="94" height="3.2" fill="#fff"/><rect class="vn-line1" x="20" y="87.5" width="52" height="3.6" rx="1.8" fill="#fff"/><rect class="vn-line2" x="20" y="94.5" width="35" height="3.6" rx="1.8" fill="#fff"/><path class="vn-tri" fill="#fff" d="M87.8 90.5h7.4q1.6 0 .7 1.3l-3.4 4.8q-1 1.3-2 0l-3.4-4.8q-.9-1.3 .7-1.3Z"/><path stroke="#fff" stroke-width="5.5" stroke-linecap="round" stroke-linejoin="round" d="M20.5 40.75H20a9.25 9.25 0 0 0-9.25 9.25V96a9.25 9.25 0 0 0 9.25 9.25H100a9.25 9.25 0 0 0 9.25-9.25V50a9.25 9.25 0 0 0-9.25-9.25h-.5"/></svg>`,
  jvn:`<svg viewBox="0 0 120 120" fill="none"><defs><mask id="ic-jvn-gear" maskUnits="userSpaceOnUse" x="50" y="0" width="54" height="44"><rect x="50" y="0" width="54" height="44" fill="#fff"/><path fill="#000" d="M50 16.8H71.2L77.2 21.6A3.6 3.6 0 0 1 79.3 25V44H50Z"/><circle cx="78.8" cy="44" r="10.2" fill="#000"/></mask></defs><g transform="translate(2.5 1.5) scale(1.16)"><g mask="url(#ic-jvn-gear)"><g class="jvn-gear"><path fill="#fff" fill-rule="evenodd" d="M88.2 19.9L91.68 20.12L91.68 23.88L88.2 24.1A11.2 11.2 0 0 1 86.46 28.29L88.77 30.91L86.11 33.57L83.49 31.26A11.2 11.2 0 0 1 79.3 33.0L79.08 36.48L75.32 36.48L75.1 33.0A11.2 11.2 0 0 1 70.91 31.26L68.29 33.57L65.63 30.91L67.94 28.29A11.2 11.2 0 0 1 66.2 24.1L62.72 23.88L62.72 20.12L66.2 19.9A11.2 11.2 0 0 1 67.94 15.71L65.63 13.09L68.29 10.43L70.91 12.74A11.2 11.2 0 0 1 75.1 11.0L75.32 7.52L79.08 7.52L79.3 11.0A11.2 11.2 0 0 1 83.49 12.74L86.11 10.43L88.77 13.09L86.46 15.71A11.2 11.2 0 0 1 88.2 19.9ZM85.51 23.2A8.4 8.4 0 0 1 83.93 27.03L81.12 24.22A4.5 4.5 0 0 0 81.54 23.2ZM82.23 28.73A8.4 8.4 0 0 1 78.4 30.31L78.4 26.34A4.5 4.5 0 0 0 79.42 25.92ZM76.0 30.31A8.4 8.4 0 0 1 72.17 28.73L74.98 25.92A4.5 4.5 0 0 0 76.0 26.34ZM70.47 27.03A8.4 8.4 0 0 1 68.89 23.2L72.86 23.2A4.5 4.5 0 0 0 73.28 24.22ZM68.89 20.8A8.4 8.4 0 0 1 70.47 16.97L73.28 19.78A4.5 4.5 0 0 0 72.86 20.8ZM72.17 15.27A8.4 8.4 0 0 1 76.0 13.69L76.0 17.66A4.5 4.5 0 0 0 74.98 18.08ZM78.4 13.69A8.4 8.4 0 0 1 82.23 15.27L79.42 18.08A4.5 4.5 0 0 0 78.4 17.66ZM83.93 16.97A8.4 8.4 0 0 1 85.51 20.8L81.54 20.8A4.5 4.5 0 0 0 81.12 19.78Z"/></g></g><g class="jvn-pc"><path fill="#fff" d="M18.2 18.5H70.4a2.5 2.5 0 0 1 1.8 .8L75.4 22.2H13.2L16.4 19.3a2.5 2.5 0 0 1 1.8-.8Z"/><path fill="#fff" fill-rule="evenodd" d="M13.5 23.4H54.5V66.2H11.5V25.4a2 2 0 0 1 2-2ZM20.3 27.2a4.5 4.5 0 0 0-4.5 4.5v26a4.5 4.5 0 0 0 4.5 4.5h26a4.5 4.5 0 0 0 4.5-4.5v-26a4.5 4.5 0 0 0-4.5-4.5Z"/><path fill="#fff" fill-rule="evenodd" d="M55.9 23.4H75.3a2.2 2.2 0 0 1 2.2 2.2V39A14.6 14.6 0 0 0 64.2 53.5V66.2H55.9ZM59.6 30.2h13.2a1.4 1.4 0 0 1 1.4 1.4v3a1.4 1.4 0 0 1-1.4 1.4H59.6a1.4 1.4 0 0 1-1.4-1.4v-3a1.4 1.4 0 0 1 1.4-1.4ZM60 31.2h12.4a.6 .6 0 0 1 .6 .6v2.6a.6 .6 0 0 1-.6 .6H60a.6 .6 0 0 1-.6-.6v-2.6a.6 .6 0 0 1 .6-.6ZM60.8 32.3h10.8v1.6H60.8ZM57.9 52.6h1.4a.4 .4 0 0 1 .4 .4v1.4a.4 .4 0 0 1-.4 .4h-1.4a.4 .4 0 0 1-.4-.4V53a.4 .4 0 0 1 .4-.4ZM61.3 52.6h1.4a.4 .4 0 0 1 .4 .4v1.4a.4 .4 0 0 1-.4 .4h-1.4a.4 .4 0 0 1-.4-.4V53a.4 .4 0 0 1 .4-.4Z"/><path fill="#fff" fill-rule="evenodd" d="M11.5 67.4H64.2V82.8H8.6a1.8 1.8 0 0 1-1.7-2.4ZM14.2 68.9a1.2 1.2 0 0 0-1.1 .8L10.3 79.4a1.2 1.2 0 0 0 1.1 1.6H61.4a1.2 1.2 0 0 0 1.2-1.2V70.1a1.2 1.2 0 0 0-1.2-1.2Z"/><rect x="14.6" y="69.8" width="6" height="2.8" rx=".7" fill="#fff"/><rect x="21.8" y="69.8" width="6" height="2.8" rx=".7" fill="#fff"/><rect x="29" y="69.8" width="6" height="2.8" rx=".7" fill="#fff"/><rect x="36.2" y="69.8" width="6" height="2.8" rx=".7" fill="#fff"/><rect x="43.4" y="69.8" width="6" height="2.8" rx=".7" fill="#fff"/><rect x="50.6" y="69.8" width="10.6" height="2.8" rx=".7" fill="#fff"/><rect x="13.4" y="73.5" width="9.2" height="2.8" rx=".7" fill="#fff"/><rect x="23.8" y="73.5" width="6" height="2.8" rx=".7" fill="#fff"/><rect x="31" y="73.5" width="6" height="2.8" rx=".7" fill="#fff"/><rect x="38.2" y="73.5" width="6" height="2.8" rx=".7" fill="#fff"/><rect x="45.4" y="73.5" width="6" height="2.8" rx=".7" fill="#fff"/><rect x="52.6" y="73.5" width="8.6" height="2.8" rx=".7" fill="#fff"/><rect x="12" y="77.2" width="6.2" height="2.8" rx=".7" fill="#fff"/><rect x="19.4" y="77.2" width="6.2" height="2.8" rx=".7" fill="#fff"/><rect x="26.8" y="77.2" width="31" height="2.8" rx=".7" fill="#fff"/><path fill="#fff" d="M6.8 84.2H64.2C64.8 86.5 66.8 88.2 69.5 89.5H9.2a2.4 2.4 0 0 1-2.4-2.4Z"/><path fill="#fff" d="M33.3 29.8C37.8 29.8 40.2 33 40.5 38.2C40.8 42 41.4 44.5 42.2 46.5C40.5 46 39.2 44.8 38.6 43.2C38.4 45.6 38 47.6 37.2 49.5C36.6 47.5 36.8 44.2 37.3 40.5L37.4 36.8L35.7 38.4L34.9 35.2L33.3 38.8L31.7 35.2L30.9 38.4L29.2 36.8L29.3 40.5C29.8 44.2 30 47.5 29.4 49.5C28.6 47.6 28.2 45.6 28 43.2C27.4 44.8 26.1 46 24.4 46.5C25.2 44.5 25.8 42 26.1 38.2C26.4 33 28.8 29.8 33.3 29.8Z"/><path fill="#fff" d="M30.1 38.8L31.6 37.4L33.3 40.2L35 37.4L36.5 38.8C36.5 41.5 35.2 43.2 33.3 43.8C31.4 43.2 30.1 41.5 30.1 38.8Z"/><path fill="#fff" d="M24.2 50.2C24.8 47.8 26.5 46.5 28.5 46L30.2 44.4L32.1 46.8L31.4 50.2Z"/><path fill="#fff" d="M42.4 50.2C41.8 47.8 40.1 46.5 38.1 46L36.4 44.4L34.5 46.8L35.2 50.2Z"/><path fill="#fff" d="M32.4 46.2H34.2L34.5 50.2H32.1Z"/><path stroke="#fff" stroke-width="1.3" stroke-linejoin="round" d="M25.6 51.2L28 49L28.4 51.2H45.4a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H21.2a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2Z"/><path stroke="#fff" stroke-width=".95" stroke-linecap="round" stroke-linejoin="round" d="M21.8 54.1H25.5M23.5 52.9C23.3 54.6 23.4 56.2 24 57.5M25.1 54.8C24.5 56.2 23.1 57.3 22.1 57C21.4 56.8 21.9 55.4 23.6 55.1C25.3 54.9 26.2 55.8 25.8 56.8C25.5 57.4 24.9 57.6 24.5 57.7"/><rect x="28.2" y="54.6" width="12.2" height="1.3" rx=".65" fill="#fff"/><path class="jvn-crt-tri" fill="#fff" d="M42.1 54.1h3.2L43.7 56.8Z"/></g><g class="jvn-nixie"><path fill="#fff" fill-rule="evenodd" d="M78.8 36.2c1.2 0 1.8 1.2 2.2 2.6c.4 1.3 1.4 2.1 2.8 2.6C88.3 43.1 91.2 47.6 91.2 53.5V76.2Q78.8 80.5 66.4 76.2V53.5C66.4 47.6 69.3 43.1 73.8 41.4c1.4-.5 2.4-1.3 2.8-2.6c.4-1.4 1-2.6 2.2-2.6ZM78.8 39.2c-.5 1.7-1.6 3.1-3.8 3.9C71.1 44.6 68.4 48.3 68.4 53.5V74.8Q78.8 78.3 89.2 74.8V53.5C89.2 48.3 86.5 44.6 82.6 43.1c-2.2-.8-3.3-2.2-3.8-3.9Z"/><path stroke="#fff" stroke-width="1.9" stroke-linecap="round" d="M71.5 50.2A8.6 8.6 0 0 1 74.4 46.5"/><g class="jvn-kanji"><path stroke="#fff" stroke-width="2.1" stroke-linecap="round" d="M73 51.8L74.5 54.6M78 51.2L78.9 54.4M84.4 51.6L82.4 54.8"/><path fill="#fff" d="M71 57H86.6V62H84.4V59.1H73.2V62H71Z"/><path stroke="#fff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" d="M74.4 61.5H83.2L78.8 64.8V72.2L76 71.8M71.4 67.2H86.2"/></g><path fill="#fff" d="M66 78.2Q78.8 82.8 91.6 78.2V84.8Q78.8 89.6 66 84.8Z"/><path stroke="#fff" stroke-width="2.2" stroke-linecap="round" d="M72.4 88.2V91.8M78.8 89.4V93.4M85.2 88.2V91.8"/></g></g></svg>`,
  person:`${ic('<circle cx="12" cy="8" r="4"/><path d="M4.5 20.5c1-4.5 3.8-6.5 7.5-6.5s6.5 2 7.5 6.5"/>', ' width="34" height="34"')}`,
  search:`${ic('<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5"/>')}`,
  star:`${ic('<path d="M12 2.5l2.9 6.1 6.6.8-4.9 4.55 1.3 6.55L12 17.25 6.1 20.5l1.3-6.55L2.5 9.4l6.6-.8z"/>')}`,
  heart:`${ic('<path d="M12 20.5s-7.5-4.8-9.3-9.3C1.4 7.8 3.6 4.5 7 4.5c2 0 3.7 1.1 5 2.8 1.3-1.7 3-2.8 5-2.8 3.4 0 5.6 3.3 4.3 6.7-1.8 4.5-9.3 9.3-9.3 9.3z"/>')}`,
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
  calendarDock:`<svg viewBox="0 0 24 24" fill="none"><rect x="3" y="5" width="18" height="16" rx="3.5" fill="currentColor" opacity=".24"/><path fill="currentColor" d="M8 2.5a1.1 1.1 0 0 1 1.1 1.1V5h5.8V3.6a1.1 1.1 0 1 1 2.2 0V5h.4A3.5 3.5 0 0 1 21 8.5V10H3V8.5A3.5 3.5 0 0 1 6.5 5h.4V3.6A1.1 1.1 0 0 1 8 2.5Z"/><rect x="6.5" y="12.5" width="3" height="2.6" rx=".8" fill="currentColor"/><rect x="10.5" y="12.5" width="3" height="2.6" rx=".8" fill="currentColor"/><rect x="14.5" y="12.5" width="3" height="2.6" rx=".8" fill="currentColor" opacity=".6"/><rect x="6.5" y="16.3" width="3" height="2.6" rx=".8" fill="currentColor" opacity=".6"/><rect x="10.5" y="16.3" width="3" height="2.6" rx=".8" fill="currentColor" opacity=".6"/></svg>`,
  heartDock:`<svg viewBox="0 0 24 24" fill="none"><path fill="currentColor" d="M12 20.5s-7.8-4.9-9.5-9.5C1.2 7.5 3.5 4.2 7 4.2c2.1 0 3.8 1.1 5 2.9 1.2-1.8 2.9-2.9 5-2.9 3.5 0 5.8 3.3 4.5 6.8-1.7 4.6-9.5 9.5-9.5 9.5Z"/><path fill="var(--on)" opacity=".32" d="M6.8 6.8c-1.4.4-2.3 1.8-1.9 3.4.2.7.8.8 1.1.2.4-.9 1-1.5 1.8-1.9.6-.3.3-1.9-1-1.7Z"/></svg>`,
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
  album:`<svg viewBox="0 0 120 120" fill="none"><defs><clipPath id="ic-alb-photo"><rect x="30.5" y="34.5" width="67" height="53" rx="3.5"/></clipPath></defs><path class="alb-back" fill="#fff" opacity=".36" d="M15.5 23.8L78 12.5a8 8 0 0 1 9.5 7l1 4.5H35a15 15 0 0 0-15 15v47.5h-2.5L8.2 34.5Q6.8 25.5 15.5 23.8Z"/><g class="alb-front"><g clip-path="url(#ic-alb-photo)"><path class="alb-glare" fill="#fff" opacity=".2" d="M51 34.5h12L48 87.5H36Z"/><path fill="#fff" opacity=".48" d="M56 87.5L74.5 63.5Q78 59 81.5 63.5L97.5 83.5V84a3.5 3.5 0 0 1-3.5 3.5Z"/><path fill="#fff" d="M30.5 84V79L49.5 56Q53.5 51.2 57.5 56L83 87.5H34a3.5 3.5 0 0 1-3.5-3.5Z"/><circle class="alb-sun" cx="82.5" cy="47.5" r="6.2" fill="#fff"/><rect class="alb-flash" x="30.5" y="34.5" width="67" height="53" rx="3.5" fill="#fff"/></g><path fill="#fff" fill-rule="evenodd" d="M35 28H93a11 11 0 0 1 11 11v54a11 11 0 0 1-11 11H35a11 11 0 0 1-11-11V39a11 11 0 0 1 11-11ZM35 34.5a4.5 4.5 0 0 0-4.5 4.5v45a3.5 3.5 0 0 0 3.5 3.5h60a3.5 3.5 0 0 0 3.5-3.5V39a4.5 4.5 0 0 0-4.5-4.5Z"/></g></svg>`,
  statsTile:`<svg viewBox="0 0 120 120" fill="none"><rect class="st-b1" x="20" y="65" width="19" height="27" rx="5" fill="#fff" opacity=".34"/><rect class="st-b2" x="50.5" y="51" width="19" height="41" rx="5" fill="#fff" opacity=".64"/><rect class="st-b3" x="81" y="35" width="19" height="57" rx="5" fill="#fff"/><rect x="16" y="96" width="88" height="6" rx="3" fill="#fff"/><path class="st-line" pathLength="100" stroke="#fff" stroke-width="6" stroke-linecap="round" stroke-linejoin="round" d="M26 51L56 38L89 20"/><circle class="st-ring" cx="90.5" cy="20" r="7" fill="none" stroke="#fff" stroke-width="2.5"/><circle class="st-dot" cx="90.5" cy="20" r="7" fill="#fff"/></svg>`,
  logros:`<svg viewBox="0 0 120 120" fill="none"><g class="lg-pend"><path class="lg-rib-l" fill="#fff" opacity=".48" d="M43 70L31 103L44 97L54 106L60 74Z"/><path class="lg-rib-r" fill="#fff" opacity=".82" d="M77 70L89 103L76 97L66 106L60 74Z"/><path class="lg-medal" fill="#fff" fill-rule="evenodd" d="M60 16a31 31 0 1 0 0 62a31 31 0 1 0 0-62ZM60 21.5a25.5 25.5 0 1 1 0 51a25.5 25.5 0 1 1 0-51ZM60 24.5a22.5 22.5 0 1 0 0 45a22.5 22.5 0 1 0 0-45ZM60 31.5L63.8 41.8L74.7 42.2L66.1 49L69.1 59.5L60 53.4L50.9 59.5L53.9 49L45.3 42.2L56.2 41.8Z"/></g><path class="lg-spark" fill="#fff" d="M96 14.5Q97.2 20.8 103.5 22Q97.2 23.2 96 29.5Q94.8 23.2 88.5 22Q94.8 20.8 96 14.5Z"/></svg>`,
};

/** Devuelve el SVG de una tesela de Inicio con IDs únicos de clipPath/mask para evitar colisiones entre pantallas o categorías repetidas. */
export const tileIcon = (key: string, uid: string) =>
  (ICON[key] ?? ICON.pc).replace(/ic-(pc-scr|vn-pop|jvn-gear|alb-photo)/g, (m) => `${m}-${uid}`);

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
