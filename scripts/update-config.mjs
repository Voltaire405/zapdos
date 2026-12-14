import assert from 'node:assert/strict';

export const repository = 'Voltaire405/zapdos';

export function validateChannel(config, pubkey) {
  const updater = config.plugins.updater;
  assert.equal(updater.pubkey, pubkey.trim(), 'La clave de publicación no corresponde a la aplicación');
  assert.equal(updater.requireSignedVersion, true, 'Falta la verificación de la versión firmada');
  assert.deepEqual(updater.endpoints, ['https://github.com/' + repository + '/releases/latest/download/latest.json']);
}

export function validateSource(branch, remote, head, upstream) {
  assert.equal(branch, 'main', 'Publica desde main');
  assert(['https://github.com/' + repository, 'git@github.com:' + repository].includes(remote.replace(/\.git$/, '')),
    'El destino de origin debe ser ' + repository);
  assert.equal(head, upstream, 'Sincroniza main con GitHub antes de publicar');
}
