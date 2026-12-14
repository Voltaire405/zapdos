// Distribución personal de macOS desde el Mac que tiene «Zapdos Dev».
import { execFileSync } from 'node:child_process';
import { createHash, verify } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import assert from 'node:assert/strict';
import { repository, validateChannel, validateSource } from './update-config.mjs';

const cli = resolve('app/ui/node_modules/.bin/tauri');
const read = path => readFileSync(path, 'utf8');
const run = (cmd, ...args) => execFileSync(cmd, args, { stdio: 'inherit' });
const output = (cmd, ...args) => execFileSync(cmd, args, { encoding: 'utf8' }).trim();
const files = ['Cargo.toml', 'Cargo.lock', 'app/ui/package.json'];

export function validateRelease(current, version) {
  assert.match(version ?? '', /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/, 'Indica VERSION=X.Y.Z');
  const parts = current.split('.').map(BigInt);
  const next = version.split('.').map(BigInt);
  const index = next.findIndex((v, i) => v !== parts[i]);
  assert(index !== -1 && next[index] > parts[index], 'La versión debe ser posterior a la actual');
}

function bump(current, version) {
  const source = read(files[0]);
  const updated = source.replace(
    /(\[workspace\.package\][^[]*?\nversion = ")([^"]+)"/,
    (_, prefix, previous) => {
      assert.equal(previous, current);
      return prefix + version + '"';
    });
  assert.notEqual(source, updated, 'No se encontró la versión del workspace');
  writeFileSync(files[0], updated);
  const ui = JSON.parse(read(files[2]));
  ui.version = version;
  writeFileSync(files[2], JSON.stringify(ui, null, 2) + '\n');
  output('cargo', 'tree', '--offline', '--workspace', '--depth', '0');
}

// Tauri codifica en base64 tanto la clave pública como la firma de Minisign.
// Comprueba el archivo y el comentario firmado que vincula la versión al paquete.
export function checkSignature(bytes, signature, publicKey, version) {
  const lines = encoded => Buffer.from(encoded, 'base64').toString().trim().split('\n');
  const key = Buffer.from(lines(publicKey)[1], 'base64');
  const [, encoded, comment, global] = lines(signature);
  const packet = Buffer.from(encoded, 'base64');
  assert.equal(packet.subarray(0, 2).toString(), 'ED');
  assert(packet.subarray(2, 10).equals(key.subarray(2, 10)), 'La firma es de otra clave');
  assert(comment.startsWith('trusted comment: ') && comment.endsWith('\tversion:' + version), 'Versión sin autenticar');
  const publicEd = { format: 'jwk', key: { kty: 'OKP', crv: 'Ed25519', x: key.subarray(10).toString('base64url') } };
  const sig = packet.subarray(10);
  assert(verify(null, createHash('blake2b512').update(bytes).digest(), publicEd, sig), 'Paquete alterado');
  const signed = Buffer.concat([sig, Buffer.from(comment.slice('trusted comment: '.length))]);
  assert(verify(null, signed, publicEd, Buffer.from(global, 'base64')), 'Comentario alterado');
}

function build(version, repo, key, dir, publish) {
  run('node', '--test', 'scripts/release.test.mjs');
  run('cargo', 'fmt', '--check');
  run('cargo', 'clippy', '--all-targets', '--', '-D', 'warnings');
  run('cargo', 'test');
  run('/usr/bin/lockf', '-k', '/private/tmp/zapdos-e2e.lock', 'cargo', 'test', '-p', 'zapdos', '--test', 'updates', '--', '--ignored');
  run('pnpm', '--dir', 'app/ui', 'test');
  run('pnpm', '--dir', 'app/ui', 'build');
  const buildArgs = ['build', '--bundles', 'app'];
  // El ensayo nunca consulta ni instala versiones del canal estable.
  if (!publish) buildArgs.push('--config', JSON.stringify({ plugins: { updater: { endpoints: [] } } }));
  execFileSync(cli, buildArgs, { cwd: 'app', stdio: 'inherit' });
  const arch = { arm64: 'aarch64', x64: 'x86_64' }[process.arch];
  assert(arch, 'Arquitectura desconocida');
  const name = 'Zapdos_' + version + '_' + arch;
  const root = join(dir, 'image');
  const app = join(root, 'Zapdos.app');
  const dmg = join(dir, name + '.dmg');
  const bundle = name + '.app.tar.gz';
  const archive = join(dir, bundle);
  run('ditto', 'target/release/bundle/macos/Zapdos.app', app);
  run('codesign', '--force', '--deep', '--sign', 'Zapdos Dev', app);
  run('codesign', '--verify', '--strict', '--deep', app);
  const field = id => output('plutil', '-extract', id, 'raw', app + '/Contents/Info.plist');
  assert.equal(field('CFBundleShortVersionString'), version);
  assert.equal(field('CFBundleIdentifier'), 'com.voltaire405.zapdos');
  assert.equal(output('lipo', '-archs', app + '/Contents/MacOS/zapdos'), arch === 'aarch64' ? 'arm64' : arch);
  run('ln', '-s', '/Applications', join(root, 'Applications'));
  run('hdiutil', 'create', '-volname', 'Zapdos', '-srcfolder', root, '-format', 'UDZO', dmg);
  run('hdiutil', 'verify', dmg);
  run('tar', '--no-mac-metadata', '--no-xattrs', '-czf', archive, '-C', root, 'Zapdos.app');
  // El secreto no se incluye en argv, en el entorno de la compilación ni en los logs.
  const password = publish ? output('/usr/bin/security', 'find-generic-password',
    '-s', 'com.voltaire405.zapdos.updater', '-a', 'zapdos-release', '-w') : '';
  execFileSync(cli, ['signer', 'sign', '-f', key, '--app-version', version, archive], {
    env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: password },
    stdio: ['ignore', 'ignore', 'inherit'],
  });
  const signature = read(archive + '.sig').trim();
  checkSignature(readFileSync(archive), signature, read(key + '.pub'), version);
  const url = 'https://github.com/' + repo + '/releases/download/v' + version + '/' + bundle;
  const manifest = { version, pub_date: new Date().toISOString(), platforms: { ['darwin-' + arch]: { url, signature } } };
  const latest = join(dir, 'latest.json');
  writeFileSync(latest, JSON.stringify(manifest, null, 2) + '\n');
  return [dmg, archive, archive + '.sig', latest];
}

function main(mode) {
  assert(['release', 'release-check'].includes(mode));
  assert.equal(process.platform, 'darwin');
  const publish = mode === 'release';
  // El empaquetado y los tests no necesitan credenciales de firma de Tauri.
  delete process.env.TAURI_SIGNING_PRIVATE_KEY;
  delete process.env.TAURI_SIGNING_PRIVATE_KEY_PATH;
  delete process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD;
  const current = JSON.parse(read(files[2])).version;
  const version = publish ? process.env.VERSION : current;
  const repo = publish ? repository : 'example/zapdos-preview';
  const tag = 'v' + version;
  const keyPath = join(homedir(), '.tauri', 'zapdos.key');
  if (publish) {
    validateRelease(current, version);
    validateSource(output('git', 'branch', '--show-current'), output('git', 'remote', 'get-url', '--push', '--all', 'origin'),
      output('git', 'rev-parse', 'HEAD'), output('gh', 'api', 'repos/' + repo + '/commits/main', '--jq', '.sha'));
    assert.equal(output('git', 'status', '--porcelain'), '', 'Hay cambios sin confirmar');
    assert.equal(output('git', 'tag', '--list', tag), '', 'El tag ya existe');
    assert(existsSync(keyPath) && existsSync(keyPath + '.pub'), 'Falta la clave de actualizaciones');
    validateChannel(JSON.parse(read('app/src-tauri/tauri.conf.json')), read(keyPath + '.pub'));
    const info = JSON.parse(output('gh', 'repo', 'view', repo, '--json', 'visibility,nameWithOwner'));
    assert.equal(info.nameWithOwner.toLowerCase(), repo.toLowerCase(), 'El repositorio de destino ha cambiado');
    assert.equal(info.visibility, 'PUBLIC', 'El actualizador necesita acceso público a los binarios');
    const tags = output('gh', 'api', 'repos/' + repo + '/git/matching-refs/tags/' + tag, '--jq', '.[].ref');
    assert(!tags.split('\n').includes('refs/tags/' + tag), 'El tag remoto ya existe');
  }
  run('pnpm', '--dir', 'app/ui', 'install', '--frozen-lockfile');
  const temp = mkdtempSync(join(tmpdir(), 'zapdos-release-'));
  const key = publish ? keyPath : join(temp, 'preview.key');
  const original = files.map(read);
  const head = publish && output('git', 'rev-parse', 'HEAD');
  let restore = false;
  let prepared;
  try {
    if (publish) {
      restore = true;
      bump(current, version);
    } else {
      output(cli, 'signer', 'generate', '--ci', '-w', key);
      process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD = '';
    }
    mkdirSync('target/releases', { recursive: true });
    const dir = mkdtempSync('target/releases/' + (publish ? tag : 'prueba') + '-');
    prepared = files.map(read);
    const assets = build(version, repo, key, dir, publish);
    console.log('Artefactos verificados en ' + dir);
    if (!publish) return;
    assert.equal(output('git', 'rev-parse', 'HEAD'), head, 'La rama cambió durante la compilación');
    assert.deepEqual(files.map(read), prepared, 'Los archivos de versión cambiaron durante la compilación');
    run('git', 'diff', '--exit-code', '--quiet', 'HEAD', '--', '.', ...files.map(file => ':(exclude)' + file));
    assert.equal(output('git', 'branch', '--show-current'), 'main', 'La rama cambió durante la compilación');
    assert.equal(output('git', 'ls-files', '--others', '--exclude-standard'), '', 'Hay archivos nuevos sin confirmar');
    run('git', 'commit', '-m', 'chore(release): ' + tag, '--', ...files);
    restore = false;
    run('git', 'tag', tag);
    const commit = output('git', 'rev-parse', 'HEAD');
    validateSource(output('git', 'branch', '--show-current'), output('git', 'remote', 'get-url', '--push', '--all', 'origin'),
      head, output('gh', 'api', 'repos/' + repo + '/commits/main', '--jq', '.sha'));
    run('git', '-c', 'credential.helper=', '-c', 'credential.helper=!gh auth git-credential',
      'push', '--atomic', 'origin', 'refs/heads/main', 'refs/tags/' + tag);
    assert.equal(output('gh', 'api', 'repos/' + repo + '/git/ref/tags/' + tag, '--jq', '.object.sha'), commit,
      'El tag publicado no apunta al commit de versión');
    const notes = 'Zapdos para macOS (' + (process.arch === 'arm64' ? 'Apple Silicon' : 'Intel') +
      '). Para instalarlo por primera vez, descarga el DMG y arrastra Zapdos a Aplicaciones. ' +
      'Firma local «Zapdos Dev», sin notarización de Apple. Las siguientes actualizaciones se reciben desde Zapdos.';
    run('gh', 'release', 'create', tag, '--repo', repo, '--verify-tag', '--draft', '--title', 'Zapdos ' + version, '--notes', notes, ...assets);
    run('gh', 'release', 'edit', tag, '--repo', repo, '--draft=false', '--latest');
  } finally {
    if (restore && output('git', 'rev-parse', 'HEAD') === head) {
      files.forEach((file, i) => {
        if (!prepared || read(file) === prepared[i]) writeFileSync(file, original[i]);
      });
    }
    rmSync(temp, { recursive: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main(process.argv[2]);
