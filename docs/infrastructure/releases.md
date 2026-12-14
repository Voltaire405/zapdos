# Publicación de Zapdos para macOS

El código, los tags y los paquetes se publican en [Voltaire405/zapdos](https://github.com/Voltaire405/zapdos). La compilación usa la arquitectura del Mac de distribución y la identidad local «Zapdos Dev». El DMG no está notarizado por Apple. La firma de las actualizaciones es independiente de la firma de macOS.

## Instalación y canal

Instala el DMG desde [la última publicación](https://github.com/Voltaire405/zapdos/releases/latest) o ejecuta `make install` desde el proyecto. Las instalaciones anteriores a 0.3.0 necesitan esta instalación manual una vez.

La clave pública y el [manifiesto del canal estable](https://github.com/Voltaire405/zapdos/releases/latest/download/latest.json) están configurados en `app/src-tauri/tauri.conf.json`. La app comprueba el origen del paquete, la firma y la versión incluida en ella. No necesita credenciales de GitHub.

## Preparar el Mac de distribución

1. Instala las dependencias con `pnpm --dir app/ui install --frozen-lockfile` y configura «Zapdos Dev» siguiendo el [README](../../README.md).
2. Autentica GitHub CLI con permisos de escritura sobre el repositorio. Comprueba la cuenta con `gh auth status`.
3. Para migrar de Mac, restaura `~/.tauri/zapdos.key` y `~/.tauri/zapdos.key.pub` desde una copia cifrada. La clave privada debe tener permisos `0600`. Restaura también la contraseña en el llavero de inicio de sesión con el servicio `com.voltaire405.zapdos.updater` y la cuenta `zapdos-release`. El script la lee únicamente para firmar.
4. Conserva una copia de seguridad cifrada de ambas claves y la contraseña fuera del Mac. No regeneres el par para una actualización ordinaria. Las instalaciones existentes solo aceptan la clave pública incorporada en la aplicación.

## Ensayo local

Ejecuta `make release-check` en la raíz. Corre la suite ligera, las pruebas de distribución y una actualización firmada sobre una aplicación temporal con un servidor local. Compila la versión actual y deja los artefactos en `target/releases/prueba-…/`. El ensayo usa una clave temporal y desactiva el canal de la aplicación empaquetada. No instala, crea commits, etiqueta ni publica. No distribuyas esos archivos.

## Publicar

Con `main` limpia y sincronizada con GitHub, elige una versión estable superior a la actual. Por ejemplo, para la primera versión con actualizaciones

```sh
make release VERSION=0.3.0
```

El comando actualiza las versiones de Rust y de la UI, ejecuta las pruebas, compila y verifica los paquetes. Crea un commit de versión y un tag y envía ambas referencias a `origin` en una sola operación atómica. Comprueba que el tag remoto apunta al commit correcto antes de crear el borrador en GitHub. Adjunta el DMG, el paquete `.app.tar.gz`, la firma y `latest.json` y publica la versión como la más reciente.

## Recuperación ante errores

- Si falla la compilación, el script intenta restaurar los archivos de versión. Revisa `git status` antes de reintentar.
- Si falla el envío después del commit, comprueba el tag local, la rama y el remoto. Resuelve cualquier divergencia antes de repetir `git push --atomic origin main refs/tags/vX.Y.Z`. No fuerces ni muevas un tag publicado.
- Si el tag ya está en GitHub, conserva los artefactos de `target/releases/vX.Y.Z-…/`. Consulta `gh release view vX.Y.Z`. Si falta el borrador, utiliza `gh release create vX.Y.Z --verify-tag --draft` con los cuatro archivos. Para completar un borrador existente, utiliza `gh release upload vX.Y.Z` con los archivos que falten. Verifica el contenido antes de ejecutar `gh release edit vX.Y.Z --draft=false --latest`.
