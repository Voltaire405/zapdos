import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { validateChannel, validateSource } from './update-config.mjs';
import { checkSignature, validateRelease } from './release.mjs';

test('solo admite versiones estables posteriores', () => {
  const validate = version => validateRelease('0.9.3', version);
  validate('0.10.0');
  validate('1.0.0');
  for (const version of ['0.9.3', '0.8.10', 'v1.0.0', '1.0.0-beta', '01.0.0', undefined]) {
    assert.throws(() => validate(version));
  }
});

test('la publicación exige el origen oficial y main sincronizada', () => {
  const remote = 'https://github.com/Voltaire405/zapdos.git';
  validateSource('main', remote, 'a', 'a');
  validateSource('main', 'git@github.com:Voltaire405/zapdos.git', 'a', 'a');
  assert.throws(() => validateSource('main', remote, 'a', 'b'));
  assert.throws(() => validateSource('dev', remote, 'a', 'a'));
  assert.throws(() => validateSource('main', remote + '.otro', 'a', 'a'));
});

test('la aplicación exige la firma de versión y el canal oficial', () => {
  const config = JSON.parse(readFileSync('app/src-tauri/tauri.conf.json', 'utf8'));
  const key = config.plugins.updater.pubkey;
  assert.match(Buffer.from(key, 'base64').toString(), /^untrusted comment: minisign public key:/);
  validateChannel(config, key);
  assert.throws(() => validateChannel(config, 'otra'));
  config.plugins.updater.requireSignedVersion = false;
  assert.throws(() => validateChannel(config, key));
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
  checkSignature(bytes, signature, pub, '1.0.0');
  assert.throws(() => checkSignature(Buffer.from('otro'), signature, pub, '1.0.0'));
  assert.throws(() => checkSignature(bytes, signature, pub, '1.0.1'));
  const fake = Buffer.from(signature, 'base64').toString().replace('version:1.0.0', 'version:1.0.1');
  assert.throws(() => checkSignature(bytes, Buffer.from(fake).toString('base64'), pub, '1.0.1'));
});
