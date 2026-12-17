// Pruebas de cómo se enseña cada fila de Ajustes. Se ejecutan con: node --test tests/settingsmeta.test.ts
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  comboButtons, controlOf, groupOf, hotkeyKeys, iconOf, layoutRows, monitorPos, previewOf, scrollToRow,
} from '../src/lib/settingsmeta.ts';
import { SET_ICON } from '../src/lib/icons.ts';

// Filas de cada sección en el PC principal y en la tablet, en el orden de SETTING_SECTIONS (controller.svelte.ts).
const READING = ['goalvn', 'goaljvn', 'goalpc', 'goalswitch', 'dskey', 'dsmodel', 'ankiurl', 'ankitest', 'ankiauto', 'ankiexe', 'ankideck', 'ankicreate', 'ankimodel', 'ankistyle',
  'map_word', 'map_reading', 'map_meaning', 'map_sentence', 'map_translation', 'map_shot', 'map_audio', 'rechotkey', 'phrasesreview'];
const SECTIONS: Record<string, string[]> = {
  general: ['sound', 'fullscreen', 'monitor', 'oncursor', 'audioout', 'audiocombo', 'audiohotkey'],
  generalTablet: ['sound', 'oncursor', 'audioout'],
  apariencia: ['theme', 'view', 'shotsview', 'shotsorder', 'collstyle', 'sgdbkey', 'sgdbauto', 'sgdbnow', 'sgdbgame'],
  mando: ['combo', 'mouse', 'hotkey', 'qmkey', 'qmpad', 'qmmouse', 'qmhold', 'qmpause', 'capsound', 'cappeek', 'caprumble', 'caponly', 'magpieexe', 'magpie'],
  mandoTablet: ['capsound', 'cappeek', 'caprumble', 'caponly', 'magpie'],
  motorMandos: ['nx_engine', 'nx_panel', 'nx_wizard', 'nx_lightbar', 'nx_lightbar_flash', 'nx_sensations', 'nx_editor', 'nx_nintendo', 'nx_swipe_profiles', 'nx_osk_global', 'nx_default_mode', 'nx_pad_bridge', 'nx_hidhide', 'nx_reclaim_auto', 'nx_reclaim_now', 'nx_restart', 'nx_selftest', 'nx_repair', 'nx_log'],
  framegen: ['fg_gpu', 'fg_monitor', 'fg_hags', 'fg_limiter', 'fg_lsexe', 'fg_lstask', 'fg_lsrestore', 'fg_optipkg', 'fg_optipatcher', 'fg_opticompat', 'fg_optiremove', 'fg_refresh'],
  conexiones: ['connname', 'connon', 'conndev', 'connrename', 'connrevoke', 'connadd', 'connport', 'connaddrs', 'connapp', 'conncreds', 'conncredsclear', 'conncursor', 'pcuse'],
  conexionesCliente: ['pcmode', 'pcmoon', 'pcwake', 'pcunpair'],
  biblioteca: ['root', 'rescan', 'addgame', 'hidden', 'showhidden', 'savesauto', 'ludusavi', 'inputmouse', 'inputkeys', 'backup', 'backupmedia', 'restore', 'autobackup', ...READING],
  bibliotecaTablet: ['rescan', 'hidden', 'showhidden', 'savesauto', 'ludusavi', 'inputmouse', 'inputkeys', 'goalvn', 'goaljvn', 'goalpc', 'goalswitch', 'dskey', 'dsmodel', 'phrasesreview'],
  milista: ['liststalled', 'liststalleddays', 'liststalledact', 'listautoplay'],
  nintendo: ['ntaccount', 'ntmin', 'ntimport', 'ntalbum', 'ntalbumkey', 'ntalbumauto', 'ntalbumnow'],
  acerca: ['update', 'bgtray', 'bgstart', 'quit'],
  acercaTablet: ['tabpc', 'tabstate', 'tabdisc'],
};

test('cada fila tiene grupo e icono existente', () => {
  for (const [sec, ids] of Object.entries(SECTIONS)) {
    for (const id of ids) {
      assert.ok(groupOf(id), `${sec}: ${id} sin grupo`);
      assert.ok(SET_ICON[iconOf(id)], `${sec}: ${id} con icono ${iconOf(id)} que no existe`);
    }
  }
});

test('los grupos de una sección no se parten', () => {
  for (const [sec, ids] of Object.entries(SECTIONS)) {
    const seen: string[] = [];
    for (const id of ids) {
      const g = groupOf(id);
      if (seen.at(-1) !== g) {
        assert.ok(!seen.includes(g), `${sec}: el grupo «${g}» sale dos veces`);
        seen.push(g);
      }
    }
  }
});

test('control según el valor', () => {
  assert.deepEqual(controlOf('sound', 'Sí', true), { kind: 'switch', on: true, extra: '' });
  assert.deepEqual(controlOf('ankiauto', 'No', false), { kind: 'switch', on: false, extra: '' });
  assert.deepEqual(controlOf('qmhold', 'Sí · 1,5 s', true), { kind: 'switch', on: true, extra: '1,5 s' });
  assert.deepEqual(controlOf('theme', 'Claro', true), { kind: 'seg' });
  assert.deepEqual(controlOf('view', 'Cuadrícula', true), { kind: 'cycle', v: 'Cuadrícula' });
  assert.deepEqual(controlOf('hidden', 'Ninguno', false), { kind: 'go', v: 'Ninguno' });
  assert.deepEqual(controlOf('tabstate', 'Conectado', false), { kind: 'info', v: 'Conectado' });
});

test('acciones, peligro y confirmación', () => {
  assert.deepEqual(controlOf('rescan', '', false), { kind: 'action', label: 'Escanear', v: '', danger: false, disabled: false });
  assert.deepEqual(controlOf('quit', '', false), { kind: 'action', label: 'Salir', v: '', danger: true, disabled: false });
  assert.deepEqual(controlOf('connrevoke', '—', false), { kind: 'action', label: 'Quitar', v: '', danger: true, disabled: true });
  assert.deepEqual(controlOf('pcunpair', 'Pulsa otra vez', false), { kind: 'action', label: 'Pulsa otra vez', v: '', danger: true, disabled: false });
  assert.deepEqual(controlOf('restore', '1,2 GB + ajustes', false), { kind: 'action', label: 'Restaurar', v: '1,2 GB + ajustes', danger: true, disabled: false });
  assert.deepEqual(controlOf('ntimport', '3 nuevos', false), { kind: 'action', label: 'Importar', v: '3 nuevos', danger: false, disabled: false });
  assert.equal(controlOf('update', 'Estás al día', false).kind, 'info');
  assert.deepEqual(controlOf('update', 'Instalar 2.15.0', false), { kind: 'action', label: 'Instalar 2.15.0', v: '', danger: false, disabled: false });
  assert.deepEqual(controlOf('update', 'Error · A para reintentar', false), { kind: 'action', label: 'Reintentar', v: 'Error', danger: false, disabled: false });
  assert.deepEqual(controlOf('ntaccount', 'Pulsa A otra vez para desconectar', false), { kind: 'action', label: 'Pulsa otra vez', v: '', danger: true, disabled: false });
  assert.deepEqual(controlOf('connapp', 'Apollo no encontrado', false), { kind: 'action', label: 'Crear', v: 'Apollo no encontrado', danger: false, disabled: true });
  assert.deepEqual(controlOf('connapp', 'Crear', false), { kind: 'action', label: 'Crear', v: '', danger: false, disabled: false });
  assert.deepEqual(controlOf('connapp', 'Actualizar', false), { kind: 'action', label: 'Actualizar', v: '', danger: false, disabled: false });
  assert.deepEqual(controlOf('fg_gpu', 'RTX 3070 · 8,0 GB', false), { kind: 'info', v: 'RTX 3070 · 8,0 GB' });
  assert.deepEqual(controlOf('fg_optipkg', 'No descargado', false), { kind: 'action', label: 'Descargar', v: 'No descargado', danger: false, disabled: false });
  assert.deepEqual(controlOf('fg_optipkg', 'v0.7.9 · 4,8 MB', false), { kind: 'action', label: 'Actualizar', v: 'v0.7.9 · 4,8 MB', danger: false, disabled: false });
  assert.deepEqual(controlOf('fg_optiremove', '', false), { kind: 'action', label: 'Limpiar', v: '', danger: true, disabled: false });
  assert.deepEqual(controlOf('fg_lsrestore', '—', false), { kind: 'action', label: 'Restaurar', v: '', danger: false, disabled: true });
});

test('vistas previas y atajos', () => {
  assert.equal(previewOf('audiocombo'), 'pad');
  assert.equal(previewOf('rescan'), 'plain');
  assert.equal(previewOf('sound'), 'sound');
  assert.equal(previewOf('fullscreen'), 'fullscreen');
  assert.equal(previewOf('caprumble'), 'rumble');
  assert.equal(previewOf('gmapp:chrome'), 'gm_app');
  assert.equal(previewOf('map_word'), 'anki');
  assert.equal(previewOf('ntmin'), 'nt_min');
  assert.equal(previewOf('nx_default_mode'), 'nx_route');
  assert.equal(previewOf('nx_pad_bridge'), 'nx_route');
  assert.equal(previewOf('nx_panel'), 'nx_overview');
  assert.equal(previewOf('nx_lightbar'), 'nx_lightbar');
  assert.equal(previewOf('nx_lightbar_flash'), 'nx_lightbar');
  assert.equal(previewOf('nx_sensations'), 'nx_sensations');
  assert.deepEqual(controlOf('nx_lightbar', 'Automático · 100%', false), { kind: 'action', label: 'Abrir', v: 'Automático · 100%', danger: false, disabled: false });
  assert.equal(previewOf('nx_engine'), 'nx_lifecycle');
  assert.equal(previewOf('nx_restart'), 'nx_lifecycle');
  assert.equal(previewOf('nx_selftest'), 'nx_lifecycle');
  assert.equal(previewOf('bgtray'), 'about_tray');
  assert.deepEqual(comboButtons('start+rb'), ['start', 'rb']);
  assert.deepEqual(comboButtons('off'), []);
  assert.deepEqual(hotkeyKeys('Ctrl+Shift+S'), ['Ctrl', 'Shift', 'S']);
  assert.deepEqual(hotkeyKeys('Desactivado'), []);
  assert.deepEqual(monitorPos('2 de 3'), { cur: 2, n: 3 });
  assert.deepEqual(monitorPos('1 de 1 · simulado'), { cur: 1, n: 1 });
  assert.deepEqual(monitorPos(''), { cur: 1, n: 1 });
});

test('maquetación de filas con títulos y desplazamiento', () => {
  const L = layoutRows(['A', 'A', 'B', 'B', 'B'], 50, 30);
  assert.deepEqual(L.y, [30, 80, 160, 210, 260]);
  assert.deepEqual(L.heads, [{ g: 'A', y: 0 }, { g: 'B', y: 130 }]);
  assert.equal(L.total, 310);
  // La primera fila de un grupo arrastra su título al subir.
  assert.equal(scrollToRow(200, 160, 50, 30, 150, 310), 130);
  // Al bajar, la fila queda pegada abajo.
  assert.equal(scrollToRow(0, 260, 50, 0, 150, 310), 160);
  // Sin pasarse del final ni del principio.
  assert.equal(scrollToRow(0, 30, 50, 30, 400, 310), 0);
});
