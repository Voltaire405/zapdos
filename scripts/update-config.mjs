// Solo se incrustan la URL pública y la clave de verificación.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

export function checkRepo(repo) {
  assert.match(repo ?? '', /^[a-zA-Z0-9-]+\/[a-zA-Z0-9_-][a-zA-Z0-9_.-]*$/, 'Indica REPO=propietario/repositorio');
}

export function updateConfig(repo, pubkey = readFileSync(join(homedir(), '.tauri/zapdos.key.pub'), 'utf8').trim()) {
  checkRepo(repo);
  const lines = Buffer.from(pubkey, 'base64').toString().trim().split('\n');
  const key = Buffer.from(lines[1] ?? '', 'base64');
  assert(lines.length === 2 && key.length === 42 && key.toString('ascii', 0, 2) === 'Ed', 'Clave pública de Tauri inválida');
  const endpoints = ['https://github.com/' + repo + '/releases/latest/download/latest.json'];
  return JSON.stringify({ plugins: { updater: { pubkey, endpoints, requireSignedVersion: true } } });
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) console.log(updateConfig(process.env.REPO));
