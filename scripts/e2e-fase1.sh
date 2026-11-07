#!/usr/bin/env bash
# E2E de la Fase 1 (tickets 06–08) contra un LLM real: el spike ejecuta un comando de
# commands.toml sobre una selección de TextEdit y pega la respuesta; después cancela una
# Invocación en vuelo pulsando ⌃⌥U dos veces. Requiere la key del proveedor en el llavero
# (service `zapdos`, account = id del proveedor).
#
# Uso: ./scripts/e2e-fase1.sh [anthropic|openai]   (por defecto anthropic)
set -euo pipefail

cd "$(dirname "$0")/.."
# Reutiliza los helpers del gate (osa, hotkey, select_all, row, clip_*…).
source scripts/gate-fase0.sh --source

PROVIDER="${1:-anthropic}"
case "$PROVIDER" in
  anthropic) KIND=anthropic; BASE=""; MODEL="${MODEL:-claude-haiku-5-5}" ;;
  openai)    KIND=openai_compat; BASE='base_url = "https://api.openai.com/v1"'; MODEL="${MODEL:-gpt-4o-mini}" ;;
  *) echo "Proveedor desconocido: $PROVIDER"; exit 2 ;;
esac
security find-generic-password -s zapdos -a "$PROVIDER" >/dev/null 2>&1 \
  || { echo "Falta la key: security add-generic-password -U -s zapdos -a $PROVIDER -w"; exit 1; }

OUT=target/e2e; mkdir -p "$OUT"
LOG="$PWD/$OUT/spike.log"     # absoluta: launchd resuelve rutas relativas desde /
REPORT="$OUT/resultado.md"
TOML="$PWD/$OUT/commands.toml"
cat > "$TOML" <<EOF
[[provider]]
id = "$PROVIDER"
kind = "$KIND"
$BASE

[[command]]
id = "mayus"
title = "Mayúsculas"
input = ["selection"]
output = "paste"
provider = "$PROVIDER"
model = "$MODEL"
system = "Devuelve exactamente el texto del usuario en mayúsculas. Sin comillas, sin puntuación añadida, sin nada más."
prompt = "{{input}}"

[[command]]
id = "largo"
title = "Respuesta larga"
input = ["selection"]
output = "paste"
provider = "$PROVIDER"
model = "$MODEL"
prompt = "Escribe un ensayo de 600 palabras sobre: {{input}}"
EOF

start_command() { # id
  stop_spike; : > "$LOG"
  launchctl submit -l "$LABEL" -o "$LOG" -e "$LOG" -- "$BIN" "$TOML" "$1"
  # Hasta 60 s: la primera lectura de la key espera al diálogo del llavero (Always Allow).
  local i; for ((i = 0; i < 600; i++)); do grep -q "residente" "$LOG" 2>/dev/null && break; sleep 0.1; done
  grep -q "residente" "$LOG" || { echo "El spike no arrancó. Log:"; cat "$LOG"; exit 1; }
}
new_doc() { # texto
  open -a TextEdit; until pgrep -xq TextEdit; do sleep 0.2; done
  osascript -e 'tell application "TextEdit" to activate' \
    -e "tell application \"TextEdit\" to make new document with properties {text:\"$1\"}" >/dev/null
  sleep 0.5; select_all; sleep 0.2
}
doc_text()  { osa 'tell application "TextEdit" to get text of front document'; }
close_doc() { osa 'tell application "TextEdit" to close front document saving no'; }
wait_report() { # lineas_antes, segundos
  local i; for ((i = 0; i < $2 * 10; i++)); do [[ "$(log_lines)" -gt "$1" ]] && return 0; sleep 0.1; done; return 1
}

say "Compilando y firmando el spike"
cargo build -q
codesign --force --sign "Zapdos Dev" "$BIN" 2>/dev/null
printf '# E2E Fase 1 (%s, %s) — %s\n\n| Prueba | Resultado | Detalle |\n|---|---|---|\n' "$PROVIDER" "$MODEL" "$(date '+%F %T')" > "$REPORT"
trap stop_spike EXIT
say "Si macOS pregunta por el llavero («zapdos-spike wants to use… zapdos»), pulsa Always Allow."

# 1. Invocación real: la respuesta del LLM reemplaza la selección y el clipboard se restaura.
say "Invocación real ($PROVIDER, $MODEL)"
start_command mayus
clip_set; clip_fingerprint > "$OUT/clip-antes.txt"
new_doc "hola zapdos"
before=$(log_lines); hotkey
wait_report "$before" 60 || true
sleep 1.5                               # retardo de restauración del clipboard
got=$(doc_text); close_doc
rep=$(last_report)
if [[ "$(printf '%s' "$got" | tr -d '[:space:][:punct:]')" == "HOLAZAPDOS" && "$rep" == *resultado=Pasted* ]]; then
  row "Invocación real" "✅" "$rep"
else
  row "Invocación real" "❌ («${got}»)" "$rep"
fi
clip_fingerprint > "$OUT/clip-despues.txt"
lost=$(grep -v ' nil$' "$OUT/clip-antes.txt" | grep -vxF -f "$OUT/clip-despues.txt" || true)
row "Clipboard tras la Invocación" "$([[ -z "$lost" ]] && echo ✅ || echo ❌)" "${lost:-tipos con datos idénticos}"

# 2. Cancelación: segundo ⌃⌥U con el stream en curso → no se pega nada.
say "Cancelación en vuelo"
start_command largo
new_doc "los relámpagos"
before=$(log_lines); hotkey; sleep 2; hotkey
wait_report "$before" 70 || true
sleep 1
got=$(doc_text); close_doc
rep=$(last_report)
if [[ "$got" == "los relámpagos" && "$rep" == *resultado=Cancelled* ]]; then
  row "Cancelación" "✅" "$rep"
else
  row "Cancelación" "❌ («${got:0:40}»)" "$rep"
fi
grep -q "permiso de Accesibilidad concedido" "$LOG" || row "Permiso" "⚠️" "el spike no tiene Accesibilidad"

say "Resumen en $REPORT"
cat "$REPORT"
