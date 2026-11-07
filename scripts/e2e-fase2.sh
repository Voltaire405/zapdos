#!/usr/bin/env bash
# E2E de la Fase 2 (ticket 09) contra Anthropic real: compila y firma Zapdos.app, la lanza
# con un commands.toml de prueba y conduce TextEdit con osascript:
#   1. arranque Accessory e instancia única;
#   2. atajo → vista de resultado → Return → la respuesta reemplaza la selección y el
#      clipboard queda intacto;
#   3. `output = "copy"` → Return deja el resultado en el clipboard sin tocar el documento;
#   4. Esc durante el stream → no se pega nada y el clipboard queda intacto.
# Ticket 11:
#   5. ⌘K → Copy Response deja el resultado en el clipboard sin tocar el documento;
#   6. clic fuera (a Script Editor) durante el stream oculta la ventana; un atajo de
#      comando en vuelo se ignora; ⌥Space reabre el resultado y Return pega en Script
#      Editor, la app activa al reabrir, sin tocar TextEdit;
#   7. un comando con un resultado pendiente terminado lo descarta y arranca.
# Requiere la key en el llavero (service `zapdos`, account `anthropic`) y Accesibilidad
# concedida a Zapdos.app (el script lo comprueba y explica cómo).
#
# Uso: ./scripts/e2e-fase2.sh
set -euo pipefail

cd "$(dirname "$0")/.."
# Reutiliza los helpers del gate (osa, jxa, say, row, select_all, stop_spike, clip_*…).
source scripts/gate-fase0.sh --source

MODEL="${MODEL:-claude-haiku-5-5}"
APP="$PWD/target/debug/bundle/macos/Zapdos.app"
BUNDLE_ID=com.voltaire405.zapdos
OUT=target/e2e2; mkdir -p "$OUT"
LOG="$PWD/$OUT/app.log"
REPORT="$OUT/resultado.md"
TOML="$PWD/$OUT/commands.toml"

security find-generic-password -s zapdos -a anthropic >/dev/null 2>&1 \
  || { echo "Falta la key: security add-generic-password -U -s zapdos -a anthropic -w"; exit 1; }

# Sin `temperature`: claude-haiku-5-5 la rechaza.
cat > "$TOML" <<EOF
[[provider]]
id = "anthropic"
kind = "anthropic"

[[command]]
id = "mayus"
title = "Mayúsculas"
hotkey = "Ctrl+Alt+U"
input = ["selection"]
provider = "anthropic"
model = "$MODEL"
system = "Devuelve exactamente el texto del usuario en mayúsculas. Sin comillas, sin puntuación añadida, sin nada más."
prompt = "{{input}}"

[[command]]
id = "copiar"
title = "Mayúsculas al clipboard"
hotkey = "Ctrl+Alt+J"
input = ["selection"]
output = "copy"
provider = "anthropic"
model = "$MODEL"
system = "Devuelve exactamente el texto del usuario en mayúsculas. Sin comillas, sin puntuación añadida, sin nada más."
prompt = "{{input}}"

[[command]]
id = "largo"
title = "Respuesta larga"
hotkey = "Ctrl+Alt+L"
input = ["selection"]
provider = "anthropic"
model = "$MODEL"
prompt = "Escribe un ensayo de 600 palabras sobre: {{input}}"
EOF

key() { # código, modificadores
  local m=""; [[ -n "${2:-}" ]] && m=" using {$2}"
  osa "tell application \"System Events\" to key code $1$m"
}
frontmost() { osa 'tell application "System Events" to get bundle identifier of first process whose frontmost is true'; }
count() { grep -c "$1" "$LOG" 2>/dev/null || true; }
wait_count() { # patrón, mínimo, segundos
  local i; for ((i = 0; i < $3 * 10; i++)); do [[ "$(count "$1")" -ge "$2" ]] && return 0; sleep 0.1; done; return 1
}
wait_front() { # bundle id, segundos
  local i; for ((i = 0; i < $2 * 10; i++)); do [[ "$(frontmost)" == "$1" ]] && return 0; sleep 0.1; done; return 1
}
last_report() { grep '^zapdos: app=' "$LOG" | tail -1 | sed 's/^zapdos: //'; }
stop_app() { pkill -x zapdos 2>/dev/null || true; local i; for ((i = 0; i < 50; i++)); do pgrep -xq zapdos || return 0; sleep 0.1; done; }
new_doc() { # texto
  open -a TextEdit; until pgrep -xq TextEdit; do sleep 0.2; done
  osa 'tell application "TextEdit" to activate' >/dev/null
  osa "tell application \"TextEdit\" to make new document with properties {text:\"$1\"}" >/dev/null
  sleep 0.5; select_all; sleep 0.2
}
# Otra app como destino al reabrir: el destino se identifica por pid.
SE=com.apple.ScriptEditor2
se_doc() { # texto
  osa "tell application \"Script Editor\" to make new document with properties {contents:\"$1\"}" >/dev/null
  osa 'tell application "Script Editor" to activate' >/dev/null; sleep 0.5; select_all; sleep 0.2
}
se_text()  { osa 'tell application "Script Editor" to get contents of front document'; }
se_close() { osa 'tell application "Script Editor" to close front document saving no' >/dev/null || true; }
doc_text()  { osa 'tell application "TextEdit" to get text of front document'; }
close_doc() { osa 'tell application "TextEdit" to close front document saving no'; }
clip_intact() { # nombre
  clip_fingerprint > "$OUT/clip-despues.txt"
  local lost; lost=$(grep -v ' nil$' "$OUT/clip-antes.txt" | grep -vxF -f "$OUT/clip-despues.txt" || true)
  row "$1" "$([[ -z "$lost" ]] && echo ✅ || echo ❌)" "${lost:-tipos con datos idénticos}"
}

say "Compilando Zapdos.app (debug) y firmándola con «Zapdos Dev»"
[[ -d app/ui/node_modules ]] || pnpm --dir app/ui install --frozen-lockfile
(cd app && ui/node_modules/.bin/tauri build --debug --bundles app) >"$OUT/build.log" 2>&1 \
  || { tail -30 "$OUT/build.log"; exit 1; }
codesign --force --deep --sign "Zapdos Dev" "$APP" 2>/dev/null

say "Arrancando Zapdos"
stop_spike   # el spike también registra ⌃⌥U
stop_app; : > "$LOG"
trap stop_app EXIT
open --env "ZAPDOS_CONFIG=$TOML" --stdout "$LOG" --stderr "$LOG" "$APP"
wait_count "zapdos: residente" 1 15 || { echo "Zapdos no arrancó. Log:"; cat "$LOG"; exit 1; }
if grep -q "falta el permiso de Accesibilidad" "$LOG"; then
  cat <<EOF

Falta el permiso de Accesibilidad para Zapdos.app (paso manual, una sola vez):
  System Settings → Privacy & Security → Accessibility → activa «Zapdos»
  (si no aparece, pulsa «+» y elige $APP).
Mientras la firme «Zapdos Dev», el permiso sobrevive a las recompilaciones.
Después vuelve a ejecutar: ./scripts/e2e-fase2.sh
EOF
  exit 1
fi

printf '# E2E Fase 2 (anthropic, %s) — %s\n\n| Prueba | Resultado | Detalle |\n|---|---|---|\n' "$MODEL" "$(date '+%F %T')" > "$REPORT"

# 1. Accessory (sin Dock ni ⌘Tab) e instancia única.
policy=$(jxa "ObjC.import('AppKit'); \$.NSRunningApplication.runningApplicationsWithBundleIdentifier('$BUNDLE_ID').firstObject.activationPolicy")
row "Sin Dock ni ⌘Tab" "$([[ "$policy" == 1 ]] && echo ✅ || echo ❌)" "activationPolicy=$policy (1 = Accessory)"
open -n "$APP"; sleep 3
n=$(pgrep -x zapdos | wc -l | tr -d ' ')
row "Instancia única" "$([[ "$n" == 1 ]] && echo ✅ || echo ❌)" "$n proceso(s) tras lanzar una segunda instancia"

say "Si macOS pregunta por el llavero («zapdos wants to use… zapdos»), pulsa Always Allow."

# 2. Return pega la respuesta sobre la selección y restaura el clipboard.
say "Atajo → vista de resultado → Return (pegar)"
clip_set; clip_fingerprint > "$OUT/clip-antes.txt"
new_doc "hola zapdos"
ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
key 32 "control down, option down"   # ⌃⌥U
if wait_count "resultado listo" $((ready + 1)) 60 && [[ "$(frontmost)" == "$BUNDLE_ID" ]]; then
  key 36                               # Return
  wait_count "^zapdos: app=" $((reports + 1)) 10 || true
  sleep 1.5                            # retardo de restauración del clipboard
  got=$(doc_text); rep=$(last_report)
  if [[ "$(printf '%s' "$got" | tr -d '[:space:][:punct:]')" == "HOLAZAPDOS" && "$rep" == *resultado=Pasted* ]]; then
    row "Return pega" "✅" "$rep"
  else
    row "Return pega" "❌ («$got»)" "$rep"
  fi
else
  row "Return pega" "❌" "la vista de resultado no apareció con foco (frente: $(frontmost)); $(tail -1 "$LOG")"
fi
close_doc
clip_intact "Clipboard tras pegar"

# 3. output = "copy": Return deja el resultado en el clipboard.
say "output = copy → Return (copiar)"
new_doc "hola zapdos"
ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
key 38 "control down, option down"   # ⌃⌥J
if wait_count "resultado listo" $((ready + 1)) 60 && [[ "$(frontmost)" == "$BUNDLE_ID" ]]; then
  key 36
  wait_count "^zapdos: app=" $((reports + 1)) 10 || true
  got=$(doc_text); clip=$(pbpaste); rep=$(last_report)
  if [[ "$got" == "hola zapdos" && "$(printf '%s' "$clip" | tr -d '[:space:][:punct:]')" == "HOLAZAPDOS" && "$rep" == *resultado=Copied* ]]; then
    row "Return copia" "✅" "$rep"
  else
    row "Return copia" "❌ (doc «$got», clipboard «${clip:0:40}»)" "$rep"
  fi
else
  row "Return copia" "❌" "la vista de resultado no apareció con foco (frente: $(frontmost)); $(tail -1 "$LOG")"
fi
close_doc

# 4. Esc durante el stream: no se pega nada y el clipboard queda intacto.
say "Esc durante el stream"
clip_set; clip_fingerprint > "$OUT/clip-antes.txt"
new_doc "los relámpagos"
reports=$(count "^zapdos: app=")
key 37 "control down, option down"   # ⌃⌥L
if wait_front "$BUNDLE_ID" 30; then
  sleep 2; key 53                      # Esc
  wait_count "^zapdos: app=" $((reports + 1)) 70 || true
  sleep 1
  got=$(doc_text); rep=$(last_report)
  if [[ "$got" == "los relámpagos" && "$rep" == *resultado=Cancelled* ]]; then
    row "Esc cancela" "✅" "$rep"
  else
    row "Esc cancela" "❌ («${got:0:40}»)" "$rep"
  fi
else
  row "Esc cancela" "❌" "la vista de resultado no tomó el foco; $(tail -1 "$LOG")"
fi
close_doc
clip_intact "Clipboard tras Esc"
# 5. ⌘K → Copy Response.
say "⌘K → Copy Response"
new_doc "hola zapdos"
ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
key 32 "control down, option down"   # ⌃⌥U
if wait_count "resultado listo" $((ready + 1)) 60 && [[ "$(frontmost)" == "$BUNDLE_ID" ]]; then
  key 40 "command down"; sleep 0.3     # ⌘K
  key 125; sleep 0.2; key 36           # ↓ (Copy Response) y Return
  wait_count "^zapdos: app=" $((reports + 1)) 10 || true
  got=$(doc_text); clip=$(pbpaste); rep=$(last_report)
  if [[ "$got" == "hola zapdos" && "$(printf '%s' "$clip" | tr -d '[:space:][:punct:]')" == "HOLAZAPDOS" && "$rep" == *resultado=Copied* ]]; then
    row "⌘K Copy Response" "✅" "$rep"
  else
    row "⌘K Copy Response" "❌ (doc «$got», clipboard «${clip:0:40}»)" "$rep"
  fi
else
  row "⌘K Copy Response" "❌" "la vista de resultado no apareció con foco (frente: $(frontmost)); $(tail -1 "$LOG")"
fi
close_doc

# 6. Clic fuera durante el stream → pendiente; atajo en vuelo ignorado; ⌥Space reabre.
say "Clic fuera durante el stream y reabrir con ⌥Space"
new_doc "los relámpagos"
ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
key 37 "control down, option down"   # ⌃⌥L
if wait_front "$BUNDLE_ID" 30; then
  sleep 1
  hidden=$(count "oculta al perder el foco")
  se_doc "destino"                     # activar otra app = clic fuera
  ignored=$(count "atajo ignorado")
  key 32 "control down, option down"   # ⌃⌥U en vuelo
  sleep 1
  if [[ "$(count "oculta al perder el foco")" -gt "$hidden" && "$(count "atajo ignorado")" -gt "$ignored" && "$(count "^zapdos: app=")" == "$reports" ]]; then
    row "Atajo en vuelo ignorado" "✅" "ventana oculta, stream sigue, sin nueva Invocación"
  else
    row "Atajo en vuelo ignorado" "❌" "ocultas=$hidden; $(tail -2 "$LOG" | tr '\n' ' ')"
  fi
  wait_count "resultado listo" $((ready + 1)) 90 || true
  key 49 "option down"                 # ⌥Space
  if wait_front "$BUNDLE_ID" 5; then
    sleep 0.5; key 36
    wait_count "^zapdos: app=" $((reports + 1)) 10 || true
    sleep 1.5
    front=$(frontmost); got=$(se_text); first=$(doc_text); rep=$(last_report)
    if [[ "$front" == "$SE" && "$got" != "destino" && ${#got} -gt 100 && "$first" == "los relámpagos" && "$rep" == *resultado=Pasted* ]]; then
      row "Reabrir y pegar" "✅" "pegó en Script Editor (activa al reabrir); $rep"
    else
      row "Reabrir y pegar" "❌ (frente $front, Script Editor «${got:0:40}», TextEdit «${first:0:40}»)" "$rep"
    fi
  else
    row "Reabrir y pegar" "❌" "⌥Space no reabrió la vista (frente: $(frontmost)); $(tail -1 "$LOG")"
  fi
  se_close
else
  row "Reabrir y pegar" "❌" "la vista de resultado no tomó el foco; $(tail -1 "$LOG")"
fi
close_doc

# 7. Un comando con un resultado pendiente terminado lo descarta.
say "Comando nuevo con un resultado pendiente"
new_doc "hola zapdos"
ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
key 32 "control down, option down"   # ⌃⌥U
if wait_count "resultado listo" $((ready + 1)) 60; then
  osa 'tell application "TextEdit" to activate' >/dev/null; sleep 0.5; select_all
  key 38 "control down, option down"   # ⌃⌥J
  wait_count "^zapdos: app=" $((reports + 1)) 10 || true
  first=$(grep '^zapdos: app=' "$LOG" | tail -1)
  if [[ "$first" == *resultado=Cancelled* ]] && wait_count "resultado listo" $((ready + 2)) 60; then
    key 36
    wait_count "^zapdos: app=" $((reports + 2)) 10 || true
    row "Comando descarta el pendiente" "$([[ "$(last_report)" == *resultado=Copied* ]] && echo ✅ || echo ❌)" "$(last_report)"
  else
    row "Comando descarta el pendiente" "❌" "${first:-sin informe}"
  fi
else
  row "Comando descarta el pendiente" "❌" "no hubo resultado; $(tail -1 "$LOG")"
fi
close_doc

grep -q "sk-ant" "$LOG" && row "Keys en el log" "❌" "revisa $LOG" || true

say "Resumen en $REPORT"
cat "$REPORT"
