import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { updateConfig } from './update-config.mjs';
import { checkSignature, validateRelease } from './release.mjs';

test('solo admite versiones estables posteriores y un repositorio explícito', () => {
  const validate = version => validateRelease('0.9.3', version, 'cuenta/binarios');
  validate('0.10.0');
  validate('1.0.0');
  for (const version of ['0.9.3', '0.8.10', 'v1.0.0', '1.0.0-beta', '01.0.0', undefined]) {
    assert.throws(() => validate(version));
  }
  assert.throws(() => validateRelease('0.2.0', '0.3.0', ''));
});

test('Tauri autentica el paquete y la versión anunciada', t => {
  const temp = mkdtempSync(join(tmpdir(), 'zapdos-sign-'));
  t.after(() => rmSync(temp, { recursive: true }));
  const key = join(temp, 'key');
  const file = join(temp, 'test.tar.gz');
  const bytes = Buffer.from('prueba');
  writeFileSync(file, bytes);
  const signer = (...args) => execFileSync('app/ui/node_modules/.bin/tauri', ['signer', ...args], {
    env: { PATH: process.env.PATH, HOME: temp, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: '' },
  });
  signer('generate', '--ci', '-w', key);
  signer('sign', '-f', key, '--app-version', '1.0.0', file);
  const signature = readFileSync(file + '.sig', 'utf8');
  const pub = readFileSync(key + '.pub', 'utf8');
  const { plugins } = JSON.parse(updateConfig('cuenta/binarios', pub));
  assert.deepEqual(plugins.updater, {
    pubkey: pub, requireSignedVersion: true,
    endpoints: ['https://github.com/cuenta/binarios/releases/latest/download/latest.json'],
  });
  assert.throws(() => updateConfig('cuenta/binarios', 'clave inválida'));
  checkSignature(bytes, signature, pub, '1.0.0');
  assert.throws(() => checkSignature(Buffer.from('otro'), signature, pub, '1.0.0'));
  assert.throws(() => checkSignature(bytes, signature, pub, '1.0.1'));
  const fake = Buffer.from(signature, 'base64').toString().replace('version:1.0.0', 'version:1.0.1');
  assert.throws(() => checkSignature(bytes, Buffer.from(fake).toString('base64'), pub, '1.0.1'));
});
