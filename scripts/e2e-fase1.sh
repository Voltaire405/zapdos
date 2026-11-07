#!/usr/bin/env bash
# E2E de la Fase 1 (tickets 06–08) contra un LLM real: el spike ejecuta un comando de
# commands.toml sobre una selección de TextEdit y pega la respuesta; después cancela una
# Invocación en vuelo pulsando ⌃⌥U dos veces. Requiere la key del proveedor en el llavero
# (service `zapdos`, account = id del proveedor).
#
# Uso: ./scripts/e2e-fase1.sh [anthropic|openai]   (por defecto anthropic)
set -euo pipefail

cd "$(dirname "$0")/.."
source scripts/lib.sh

PROVIDER="${1:-anthropic}"
case "$PROVIDER" in
  anthropic) KIND=anthropic; BASE=""; MODEL="${MODEL:-claude-haiku-5-5}" ;;
  openai)    KIND=openai_compat; BASE='base_url = "https://api.openai.com/v1"'; MODEL="${MODEL:-gpt-4o-mini}" ;;
  *) echo "Proveedor desconocido: $PROVIDER"; exit 2 ;;
esac
require_key "$PROVIDER"
KEYS="$PWD/target/e2e/keys"; make_test_keys "$KEYS"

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
  # `launchctl submit` no pasa variables de entorno: /usr/bin/env las pone y hace exec del spike.
  launchctl submit -l "$LABEL" -o "$LOG" -e "$LOG" -- /usr/bin/env "ZAPDOS_TEST_KEYS_DIR=$KEYS" "$BIN" "$TOML" "$1"
  # Hasta 60 s: la primera lectura de la key espera al diálogo del llavero (Always Allow).
  wait_until 60 grep -q "residente" "$LOG" 2>/dev/null \
    || { echo "El spike no arrancó. Log:"; cat "$LOG"; exit 1; }
}
wait_report() { wait_until "$2" more_reports "$1"; } # lineas_antes, segundos

say "Compilando y firmando el spike"
cargo build -q
codesign --force --sign "Zapdos Dev" "$BIN" 2>/dev/null
printf '# E2E Fase 1 (%s, %s) — %s\n\n| Prueba | Resultado | Detalle |\n|---|---|---|\n' "$PROVIDER" "$MODEL" "$(date '+%F %T')" > "$REPORT"
trap 'stop_spike; forget_test_keys "$KEYS"' EXIT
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
clip_intact "Clipboard tras la Invocación"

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
