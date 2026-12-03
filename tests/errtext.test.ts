import test from 'node:test';
import assert from 'node:assert/strict';
import { errMessage, errText } from '../src/lib/errtext.ts';

test('causas conocidas del sistema en llano', () => {
  assert.equal(errText('Access is denied. (os error 5)'), 'no hay permiso para tocar ese archivo');
  assert.equal(errText(new Error('The process cannot access the file because it is being used by another process. (os error 32)')), 'el archivo está abierto en otro programa');
  assert.equal(errText('El sistema no puede encontrar el archivo especificado. (os error 2)'), 'no se encuentra el archivo o la carpeta');
  assert.equal(errText(new TypeError('Failed to fetch')), 'no hay conexión');
  assert.equal(errText('tcp connect error: Se agotó el tiempo (os error 10060)'), 'no respondió a tiempo');
  assert.equal(errText('tcp connect error: el equipo no se encuentra (os error 10051)'), 'no hay conexión');
});

test('mensaje propio legible: sin prefijo y en minúscula', () => {
  assert.equal(errText('Error: Ese juego ya tiene una copia con ese nombre.'), 'ese juego ya tiene una copia con ese nombre');
  assert.equal(errText({ message: 'La carpeta está vacía' }), 'la carpeta está vacía');
});

test('lo técnico no se enseña', () => {
  assert.equal(errText('called `Option::unwrap()` on a `None` value'), '');
  assert.equal(errText({}), '');
  assert.equal(errText(undefined), '');
  assert.equal(errText('x'.repeat(200)), '');
});

test('errMessage junta acción y causa', () => {
  assert.equal(errMessage('No se pudo guardar la copia', 'os error 112'), 'No se pudo guardar la copia: no queda espacio en el disco');
  assert.equal(errMessage('No se pudo guardar la copia', {}), 'No se pudo guardar la copia');
});
