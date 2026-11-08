#!/usr/bin/env bash
# Latencia de apertura del launcher (ticket 02): 20 aperturas con ⌃⌥K y TextEdit al frente.
# Pasa si el p95 de `launcher visible_ms` (hasta la ventana visible y clave) es < 200 ms en
# las 20 y la misma tecla la cierra devolviendo el frente a TextEdit (toggle). Abrir no lee
# nada del destino, así que la app al frente no cambia la latencia (medido el 2026-11-08:
# p95 5,7/5,2/5,8 ms con TextEdit/Chrome/VS Code). Sin key ni red; las teclas van por System
# Events (Accesibilidad para la terminal).
#
# Córrelo al tocar la apertura del launcher o el panel (ver TESTING.md).
# Uso: ./scripts/e2e-latencia.sh        (SKIP_BUILD=1 reutiliza el .app ya compilado)
set -euo pipefail

cd "$(dirname "$0")/.."
PREFIX=zapdos
source scripts/lib.sh

APP="$PWD/target/debug/bundle/macos/Zapdos.app"
BUNDLE_ID=com.voltaire405.zapdos
OUT=target/e2e-latencia; mkdir -p "$OUT"
LOG="$PWD/$OUT/app.log"
REPORT="$OUT/resultado.md"
TOML="$PWD/$OUT/commands.toml"
printf '[launcher]\nhotkey = "Ctrl+Alt+K"\n' > "$TOML"

if [[ -z "${SKIP_BUILD:-}" ]]; then
  say "Compilando Zapdos.app (debug) y firmándola con «Zapdos Dev»"
  [[ -d app/ui/node_modules ]] || pnpm --dir app/ui install --frozen-lockfile
  (cd app && ui/node_modules/.bin/tauri build --debug --bundles app) >"$OUT/build.log" 2>&1 \
    || { tail -30 "$OUT/build.log"; exit 1; }
  codesign --force --deep --sign "Zapdos Dev" "$APP" 2>/dev/null
fi

say "Arrancando Zapdos"
stop_spike; stop_app; : > "$LOG"
trap stop_app EXIT
open --env "ZAPDOS_CONFIG=$TOML" --stdout "$LOG" --stderr "$LOG" "$APP"
wait_count "atajo Ctrl+Alt+K → launcher" 1 15 || { echo "Zapdos no registró ⌃⌥K. Log:"; cat "$LOG"; exit 1; }

printf '# E2E latencia del launcher — %s\n\n| Prueba | Resultado | Detalle |\n|---|---|---|\n' "$(date '+%F %T')" > "$REPORT"
launcher() { key 40 "control down, option down"; }   # ⌃⌥K
p95() { sort -n | awk '{a[NR] = $1} END {i = int(NR * 0.95 + 0.999); print a[i > NR ? NR : i]}'; }

say "p95 hasta la ventana visible y clave (20 aperturas, TextEdit al frente)"
new_doc "medir la latencia"
ok=0; toggled=0; : > "$OUT/visible.txt"
for _ in $(seq 20); do
  opened=$(count "launcher visible_ms")
  launcher
  if wait_count "launcher visible_ms" $((opened + 1)) 5 && wait_key 2; then
    ok=$((ok + 1))
    grep -o 'launcher visible_ms=[0-9.]*' "$LOG" | tail -1 | cut -d= -f2 >> "$OUT/visible.txt"
  fi
  sleep 0.3; launcher               # la misma tecla lo cierra (sin línea que esperar antes)
  wait_hidden 2 && front_is com.apple.TextEdit && toggled=$((toggled + 1))
  sleep 0.3                         # sin línea que esperar entre cerrar y reabrir
done
close_doc
p=$(p95 < "$OUT/visible.txt")
row "p95 visible (TextEdit)" "$(awk -v p="${p:-999}" -v n=$ok 'BEGIN {print (p < 200 && n == 20) ? "✅" : "❌"}')" \
  "${p:-?} ms en $ok/20 aperturas visibles y clave (objetivo < 200 ms)"
row "Toggle" "$([[ $toggled == 20 ]] && echo ✅ || echo ❌)" "$toggled/20 cerradas con la misma tecla, TextEdit al frente"

say "Resumen en $REPORT"
cat "$REPORT"
! grep -q '❌' "$REPORT"
