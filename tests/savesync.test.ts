import test from 'node:test';
import assert from 'node:assert/strict';
import { fmtElapsedShort } from '../src/lib/format.ts';
import type { ConflictReason, SaveSyncEntry, SaveSyncResult, SyncResolution } from '../src/lib/clientgames.ts';

test('fmtElapsedShort devuelve vacío sin marca válida', () => {
  assert.equal(fmtElapsedShort(0, 100000), '');
  assert.equal(fmtElapsedShort(-5, 100000), '');
});

test('fmtElapsedShort formatea minutos, horas y días', () => {
  const now = 10 * 86_400_000;
  assert.equal(fmtElapsedShort(now - 20_000, now), '< 1 min');
  assert.equal(fmtElapsedShort(now - 12 * 60_000, now), '12 min');
  assert.equal(fmtElapsedShort(now - 3 * 3_600_000 - 10 * 60_000, now), '3 h');
  assert.equal(fmtElapsedShort(now - 2 * 86_400_000 - 5 * 3_600_000, now), '2 d');
});

test('tipos de SyncResolution y estado conflict con conflictReason', () => {
  const resolutions: SyncResolution[] = ['push', 'pull', 'keep_both', 'keep_both_pull', 'keep_both_push'];
  assert.equal(resolutions.length, 5);

  const reason: ConflictReason = 'diverged';
  const entry: SaveSyncEntry = {
    lastSyncedMs: 1000,
    dirty: true,
    dirtySinceMs: 2000,
    lastAttemptMs: 3000,
    status: 'conflict',
    conflictSide: reason,
    conflictReason: reason,
    lastError: 'Las partidas cambiaron en ambos equipos',
    hostCreatedMs: 2500,
    lastFingerprint: 'legacy-fp',
    baseContentFp: 'sha-base',
    hostContentFp: 'sha-host',
    localContentFp: 'sha-local',
  };
  const result: SaveSyncResult = {
    status: 'conflict',
    conflictSide: 'diverged',
    conflictReason: 'diverged',
    files: 3,
    registry: 0,
    newestHostMs: 2500,
    newestLocalMs: 2800,
    hostName: 'PC principal',
    message: 'Conflicto divergente',
    syncedMs: 1000,
    dirtySinceMs: 2000,
  };
  assert.equal(entry.status, 'conflict');
  assert.equal(entry.conflictReason, 'diverged');
  assert.equal(result.conflictReason, 'diverged');
});
