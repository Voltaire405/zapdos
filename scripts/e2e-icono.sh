#!/usr/bin/env bash
# E2E del icono de estado (ticket 12), sin teclado ni red: compila Zapdos.app en debug, la
# lanza con un commands.toml de prueba y pulsa ítems del menú con `zapdos --tray=<id>` (solo
# en depuración; la segunda instancia lo reenvía a la primera). Cada cambio del icono deja en
# el log una línea `tray estado=… visible=… tooltip=«…» menu=…` que es lo que se comprueba.
#
# Uso: ./scripts/e2e-icono.sh        (SKIP_BUILD=1 reutiliza el .app ya compilado)
set -euo pipefail

cd "$(dirname "$0")/.."
source scripts/gate-fase0.sh --source   # say, row, stop_spike
# El menú volcado lleva `|`: se escapa para no romper la tabla Markdown.
row() { printf '| %s | %s | %s |\n' "$1" "$2" "${3//|/\\|}" >> "$REPORT"; printf '  %-28s %-10s %s\n' "$1" "$2" "$3"; }

APP="$PWD/target/debug/bundle/macos/Zapdos.app"
OUT=target/e2e-icono; mkdir -p "$OUT"
LOG="$PWD/$OUT/app.log"
REPORT="$OUT/resultado.md"
TOML="$PWD/$OUT/commands.toml"

# Un servidor que acepta y no responde: el stream queda en vuelo hasta cerrarlo.
STALL_PORT=8799
valid() { # visible
  cat > "$TOML" <<EOF
[launcher]
hotkey = "Alt+Space"

[tray]
visible = $1

[[provider]]
id = "local"
kind = "openai_compat"
base_url = "http://127.0.0.1:$STALL_PORT/v1"
requires_key = false

[[command]]
id = "mayus"
title = "Mayúsculas"
hotkey = "Ctrl+Alt+U"
input = ["selection", "clipboard"]
provider = "local"
model = "x"
prompt = "{{input}}"
EOF
}
broken() { printf '[launcher]\nhotkey = "Alt+Space"\nvisible = sí\n' > "$TOML"; }   # línea 3

count() { grep -c "$1" "$LOG" 2>/dev/null || true; }
last_tray() { grep '^zapdos: tray ' "$LOG" | tail -1; }
click() { "$APP/Contents/MacOS/zapdos" "--tray=$1" >/dev/null 2>&1 || true; }
# Pulsa un ítem y espera la siguiente línea de tray que contenga el patrón.
expect() { # nombre, ítem, patrón
  local before; before=$(count '^zapdos: tray ')
  click "$2"
  local i line=""
  for ((i = 0; i < 50; i++)); do
    line=$(grep '^zapdos: tray ' "$LOG" | tail -n +"$((before + 1))" | grep -F -- "$3" | tail -1 || true)
    [[ -n "$line" ]] && break; sleep 0.1
  done
  row "$1" "$([[ -n "$line" ]] && echo ✅ || echo ❌)" "${line:-$(last_tray)}"
}
stop_app() { pkill -x zapdos 2>/dev/null || true; local i; for ((i = 0; i < 50; i++)); do pgrep -xq zapdos || return 0; sleep 0.1; done; }

if [[ -z "${SKIP_BUILD:-}" ]]; then
  say "Compilando Zapdos.app (debug)"
  [[ -d app/ui/node_modules ]] || pnpm --dir app/ui install --frozen-lockfile
  (cd app && ui/node_modules/.bin/tauri build --debug --bundles app) >"$OUT/build.log" 2>&1 \
    || { tail -30 "$OUT/build.log"; exit 1; }
  codesign --force --deep --sign "Zapdos Dev" "$APP" 2>/dev/null || true
fi

printf '# E2E icono de estado — %s\n\n| Prueba | Resultado | Detalle |\n|---|---|---|\n' "$(date '+%F %T')" > "$REPORT"

say "Template images"
for s in idle running paused attention; do
  w1=$(sips -g pixelWidth app/src-tauri/icons/tray/$s.png | awk '/pixelWidth/{print $2}')
  w2=$(sips -g pixelWidth "app/src-tauri/icons/tray/$s@2x.png" | awk '/pixelWidth/{print $2}')
  row "Icono $s" "$([[ $w1 == 18 && $w2 == 36 ]] && echo ✅ || echo ❌)" "${w1}px / ${w2}px"
done
n=$(shasum app/src-tauri/icons/tray/*@2x.png | awk '{print $1}' | sort -u | wc -l | tr -d ' ')
row "Un dibujo por estado" "$([[ $n == 4 ]] && echo ✅ || echo ❌)" "$n dibujos distintos"

say "Arranque"
stop_spike; stop_app; : > "$LOG"
trap stop_app EXIT
valid true
t0=$(perl -MTime::HiRes=time -e 'printf "%d", time*1000')
open --env "ZAPDOS_CONFIG=$TOML" --stdout "$LOG" --stderr "$LOG" "$APP"
for ((i = 0; i < 100; i++)); do grep -q 'estado=idle visible=true' "$LOG" 2>/dev/null && break; sleep 0.05; done
ms=$(( $(perl -MTime::HiRes=time -e 'printf "%d", time*1000') - t0 ))
row "Icono al arrancar" "$( ((ms <= 1000)) && echo ✅ || echo ⚠️)" "${ms} ms desde open (incluye lanzar el proceso)"
line=$(last_tray)
[[ "$line" == *"tooltip=«Zapdos · ⌥Space abre el launcher»"* && "$line" == *"Abrir launcher [Alt+Space]"* ]] \
  && row "Idle: atajo real" "✅" "$line" || row "Idle: atajo real" "❌" "$line"

say "Pausar y reanudar atajos"
expect "Pausar" pause 'estado=paused visible=true tooltip=«Zapdos · atajos en pausa»'
grep -q 'zapdos: atajos en pausa' "$LOG" && row "Atajos desregistrados" "✅" "unregister_all" || row "Atajos desregistrados" "❌" ""
regs=$(count 'atajo Ctrl+Alt+U → mayus')
expect "Reanudar" pause 'estado=idle'
[[ $(count 'atajo Ctrl+Alt+U → mayus') -gt $regs ]] && row "Atajos restaurados" "✅" "Ctrl+Alt+U → mayus" || row "Atajos restaurados" "❌" ""

say "Error en commands.toml"
broken; regs=$(count 'atajo Ctrl+Alt+U')
expect "Attention con la línea" reload 'estado=attention visible=true tooltip=«Zapdos · Error en commands.toml (línea 3)»'
[[ $(count 'atajo Ctrl+Alt+U') == "$regs" ]] && row "Sigue la última válida" "✅" "sin re-registrar atajos" || row "Sigue la última válida" "❌" ""
valid true
expect "Recuperación" reload 'estado=idle'

say "Cambio del atajo del launcher"
sed -i '' 's/^hotkey = "Alt+Space"/hotkey = "Ctrl+Alt+Space"/' "$TOML"
expect "Atajo actualizado" reload 'tooltip=«Zapdos · ⌃⌥Space abre el launcher» menu=Abrir launcher [Ctrl+Alt+Space]'
valid true; click reload

say "[tray] visible = false"
valid false
expect "Oculto" reload 'estado=idle visible=false'
broken
expect "Visible en attention" reload 'estado=attention visible=true'
valid true; click reload

say "Comando desde el menú (entrada del clipboard; el proveedor no responde)"
clip_saved=$(pbpaste 2>/dev/null || true)
printf 'hola' | pbcopy
nc -l "$STALL_PORT" >/dev/null 2>&1 & stall=$!
sleep 0.3
expect "Running" recent:mayus 'Cancelar: Mayúsculas'
click cancel
kill "$stall" 2>/dev/null || true; wait "$stall" 2>/dev/null || true
printf '%s' "$clip_saved" | pbcopy
for ((i = 0; i < 100; i++)); do [[ "$(last_tray)" == *estado=idle* ]] && break; sleep 0.1; done
line=$(last_tray)
[[ "$line" == *estado=idle* && "$line" == *"| Mayúsculas |"* ]] && row "Reciente en el menú" "✅" "$line" || row "Reciente en el menú" "❌" "$line"

say "Iniciar con la sesión (se activa y se vuelve a desactivar)"
ls ~/Library/LaunchAgents > "$OUT/agents-antes.txt" 2>/dev/null || true
expect "Autostart activado" autostart '[x] Iniciar con la sesión'
agent=$(ls ~/Library/LaunchAgents 2>/dev/null | grep -vxF -f "$OUT/agents-antes.txt" || true)
expect "Autostart desactivado" autostart '[ ] Iniciar con la sesión'
row "LaunchAgent" "$([[ -n "$agent" && ! -e ~/Library/LaunchAgents/$agent ]] && echo ✅ || echo ❌)" "creado y borrado: ${agent:-ninguno}"

say "Salir"
click quit
for ((i = 0; i < 70; i++)); do pgrep -xq zapdos || break; sleep 0.1; done
pgrep -xq zapdos && row "Salir" "❌" "sigue en marcha" || row "Salir" "✅" "proceso terminado"

grep -q 'no válido en el menú' "$LOG" && row "Atajos en el menú" "❌" "$(grep 'no válido en el menú' "$LOG" | head -1)" \
  || row "Atajos en el menú" "✅" "muda aceptó todos los aceleradores"

say "Resumen en $REPORT"
cat "$REPORT"
