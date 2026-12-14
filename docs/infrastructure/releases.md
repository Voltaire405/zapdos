# Publicar Zapdos desde el Mac de desarrollo

La distribución personal usa la identidad local «Zapdos Dev». Solo genera la arquitectura del Mac que compila. El DMG no está notarizado. La firma de Tauri protege las actualizaciones y es independiente del certificado de macOS.

## Ensayo local

Ejecuta `make release-check` en la raíz. Corre la suite ligera, las pruebas del empaquetado y una actualización firmada en una carpeta temporal con un servidor local, compila la versión actual y deja los artefactos en `target/releases/prueba-…/`. Usa una clave temporal y una URL de ejemplo. No instala, crea commits, etiqueta ni publica. No distribuyas esos archivos.

## Preparación de la primera publicación

1. Instala la UI con `pnpm --dir app/ui install --frozen-lockfile`. Configura «Zapdos Dev» como indica el README.
2. Crea una sola vez la clave de Tauri con los comandos siguientes. Usa una contraseña y conserva una copia de seguridad cifrada fuera del repositorio.
3. Prepara un repositorio público de binarios con un README y autentica GitHub CLI con permisos para publicar allí. Los archivos publicados serán accesibles sin autenticación. El código fuente se mantiene en su repositorio privado.

```sh
mkdir -p ~/.tauri
(umask 077 && app/ui/node_modules/.bin/tauri signer generate -w ~/.tauri/zapdos.key)
```

## Activar el canal en este Mac

Una instalación anterior al actualizador necesita una última instalación manual. Ejecuta `make install REPO=PROPIETARIO/REPOSITORIO` desde el proyecto con la misma clave pública que utilizarás al publicar. También puedes instalar el DMG de la primera publicación. A partir de ahí, distribuye las nuevas versiones con el mismo repositorio y clave. Volver a ejecutar `make install` sin `REPO` genera una versión sin canal.

Ambos comandos de distribución incorporan la clave de `~/.tauri/zapdos.key.pub` y consultan `https://github.com/PROPIETARIO/REPOSITORIO/releases/latest/download/latest.json`. Hasta que haya una primera publicación, la comprobación fallará y se reintentará más tarde. La clave privada solo se necesita al firmar. El actualizador comprueba el origen del archivo, la firma y la versión vinculada a ella antes de instalar. Nunca envía la key del proveedor a GitHub.

## Publicación real

Con el árbol limpio, elige una versión estable superior y el repositorio de binarios. Sustituye los valores del ejemplo antes de ejecutar el comando.

```sh
make release VERSION=0.3.0 REPO=PROPIETARIO/REPOSITORIO
```

El comando sincroniza las versiones de Rust y de la UI, prueba, compila y verifica las firmas. Pide la contraseña de la clave de Tauri justo al firmar, sin mostrarla en pantalla. Crea el commit y el tag local en el repositorio de código. No ejecuta `git push`. GitHub CLI crea la release en borrador en el repositorio de binarios, adjunta el DMG, el paquete `.app.tar.gz`, la firma y `latest.json`, y la publica como la más reciente. El tag de distribución se crea sobre la rama predeterminada del repositorio de binarios.

Si la compilación falla antes del commit, el script restaura los tres archivos de versión. Si GitHub falla después del commit, conserva el tag local y los artefactos de `target/releases/v…/`. Comprueba el borrador con `gh release view vX.Y.Z --repo PROPIETARIO/REPOSITORIO`. Antes de publicarlo, confirma que estén los cuatro archivos de esa versión. Si falta alguno, súbelo con `gh release upload`. Si no existe borrador, créalo con `gh release create --draft` y los cuatro archivos. Termina con `gh release edit vX.Y.Z --repo PROPIETARIO/REPOSITORIO --draft=false --latest`.
