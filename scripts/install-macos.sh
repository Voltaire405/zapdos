#!/bin/bash
# Instalación local desde la raíz del proyecto, bajo el bloqueo de make install.
set -euo pipefail

destination=/Applications/Zapdos.app
binary="$destination/Contents/MacOS/zapdos"
agent="$HOME/Library/LaunchAgents/Zapdos.plist"
identity="Zapdos Dev"

fail() { echo "Zapdos: $*" >&2; exit 1; }
check_destination() {
    [[ ! -L "$destination" ]] || fail "El destino es un enlace simbólico."
    if [[ -e "$destination" ]]; then
        [[ $(plutil -extract CFBundleIdentifier raw "$destination/Contents/Info.plist") == com.voltaire405.zapdos ]] ||
            fail "Ya hay otra aplicación en $destination."
    fi
    if pgrep -f '^/Applications/Zapdos\.app/Contents/MacOS/zapdos( |$)' >/dev/null; then
        fail "Sal de Zapdos desde el icono de estado y vuelve a ejecutar make install."
    fi
}

[[ $(uname -s) == Darwin && -w /Applications ]] || fail "Se necesita macOS y acceso de escritura a /Applications."
check_destination
security find-identity -v -p codesigning | grep -F '"Zapdos Dev"' >/dev/null ||
    fail "Falta la identidad de firma. Ejecuta ./scripts/setup-firma-macos.sh."
pnpm --dir app/ui install --frozen-lockfile
config='{}'
if [[ -n "${REPO:-}" ]]; then
    config=$(node scripts/update-config.mjs)
fi
(cd app && ui/node_modules/.bin/tauri build --bundles app --config "$config")

stage=$(mktemp -d /Applications/.zapdos.XXXXXXXX)
cleanup() {
    if [[ -d "$stage/previous" ]]; then
        if [[ -e "$destination" ]] || ! mv "$stage/previous" "$destination"; then
            echo "La versión anterior se conserva en $stage/previous" >&2
            return
        fi
    fi
    rm -rf "$stage"
}
trap cleanup EXIT
candidate="$stage/Zapdos.app"
ditto target/release/bundle/macos/Zapdos.app "$candidate"
codesign --force --deep --sign "$identity" "$candidate"
codesign --verify --strict --deep "$candidate"
[[ -x "$candidate/Contents/MacOS/zapdos" && $(plutil -extract CFBundleIdentifier raw "$candidate/Contents/Info.plist") == com.voltaire405.zapdos ]] ||
    fail "La compilación no corresponde a Zapdos."

check_destination
if [[ -e "$destination" ]]; then
    mv "$destination" "$stage/previous"
fi
mv "$candidate" "$destination"
rm -rf "$stage/previous"

# Solo migrar un inicio automático ya configurado por Zapdos.
if [[ -f "$agent" && ! -L "$agent" ]]; then
    old=$(plutil -extract ProgramArguments.0 raw "$agent")
    if [[ "$old" != "$binary" && "$old" == */zapdos && $(plutil -extract Label raw "$agent") == Zapdos ]]; then
        plutil -replace ProgramArguments.0 -string "$binary" "$agent"
    fi
fi
echo "Zapdos instalado. Para abrirlo, ejecuta open $destination"
