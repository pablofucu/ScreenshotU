import test from 'node:test';
import assert from 'node:assert/strict';
import { mergePendingShots, UNCLASSIFIED_GAME_ID, type PendingShot } from '../src/lib/pending_shots.ts';
import type { Library } from '../src/lib/types.ts';

function sampleLib(): Library {
  return {
    hidden: [],
    platforms: [
      {
        id: 'pc',
        name: 'PC',
        folder: 'PC',
        accent: 0,
        icon: 'pc',
        titles: [
          {
            id: 'sin-clasificar',
            name: 'Sin clasificar',
            folder: 'Sin clasificar',
            dir: 'P:\\Capturas\\PC\\Sin clasificar',
            hasFolder: true,
            gameId: null,
            source: null,
            launchable: false,
            cover: null,
            hero: null,
            logo: null,
            shots: [],
          } as Library['platforms'][0]['titles'][0],
        ],
      },
      {
        id: 'vn',
        name: 'Novelas visuales',
        folder: 'Novelas visuales',
        accent: 1,
        icon: 'vn',
        titles: [
          {
            id: 'manual:ef',
            name: 'Ef',
            folder: 'ef - a fairy tale of the two',
            dir: 'P:\\Capturas\\Novelas visuales\\ef - a fairy tale of the two',
            hasFolder: true,
            gameId: 'manual:ef',
            source: 'manual',
            launchable: true,
            cover: null,
            hero: null,
            logo: null,
            shots: [
              { path: 'P:\\Capturas\\Novelas visuales\\ef - a fairy tale of the two\\Ef_2026-12-22_04-16-41.png', mtime: 1000, date: 1000, width: 1920, height: 1080 },
            ],
          } as Library['platforms'][0]['titles'][0],
        ],
      },
    ],
  };
}

test('mergePendingShots añade capturas offline al juego correspondiente y las ordena más recientes primero', () => {
  const lib = sampleLib();
  const pending: PendingShot[] = [
    {
      gameId: 'manual:ef',
      path: 'C:\\Users\\pablo\\AppData\\Roaming\\app.visorcapturas.desktop\\pending-shots\\abc\\Ef_2026-12-23_03-51-14.png',
      name: 'Ef_2026-12-23_03-51-14.png',
      mtime: 5000,
      date: 5000,
      width: 1920,
      height: 1080,
      size: 123456,
    },
    // Duplicada de una que ya existe en el host (mismo nombre y fecha cercana) -> no debe duplicarse.
    {
      gameId: 'manual:ef',
      path: 'C:\\Users\\pablo\\AppData\\Roaming\\app.visorcapturas.desktop\\pending-shots\\abc\\Ef_2026-12-22_04-16-41.png',
      name: 'Ef_2026-12-22_04-16-41.png',
      mtime: 1500,
      date: 1000,
      width: 1920,
      height: 1080,
      size: 100000,
    },
    // Sin clasificar -> va a la carpeta existente Sin clasificar sin crear categorías.
    {
      gameId: UNCLASSIFIED_GAME_ID,
      path: 'C:\\Users\\pablo\\AppData\\Roaming\\app.visorcapturas.desktop\\pending-shots\\zzz\\Sin clasificar_2026-12-23_04-00-00.png',
      name: 'Sin clasificar_2026-12-23_04-00-00.png',
      mtime: 6000,
      date: 6000,
      width: 1280,
      height: 720,
      size: 55555,
    },
  ];

  const paths = mergePendingShots(lib, pending);
  assert.equal(paths.size, 2);
  assert.equal(lib.platforms.length, 2);

  const efShots = lib.platforms[1].titles[0].shots;
  assert.equal(efShots.length, 2);
  assert.equal(efShots[0].path, pending[0].path);
  assert.equal(efShots[1].date, 1000);

  const unclassShots = lib.platforms[0].titles[0].shots;
  assert.equal(unclassShots.length, 1);
  assert.equal(unclassShots[0].path, pending[2].path);
});
