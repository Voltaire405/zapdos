#!/usr/bin/env bash
# E2E de la Fase 2 (ticket 09) contra Anthropic real: compila y firma Zapdos.app, la lanza
# con un commands.toml de prueba y conduce TextEdit con osascript:
#   1. arranque Accessory e instancia única;
#   2. atajo → vista de resultado → Return → la respuesta reemplaza la selección y el
#      clipboard queda intacto;
#   3. `output = "copy"` → Return deja el resultado en el clipboard sin tocar el documento;
#   4. Esc durante el stream → no se pega nada y el clipboard queda intacto;
#   5. launcher (ticket 10): atajo → «upp» → Return → Return reemplaza la selección, el uso
#      reciente se guarda y Tab escribe el argumento (a mano: ver LAUNCHER_TYPING).
#      Ticket 02: abrir y Esc no tocan el clipboard ni publican teclas; el
#      comando elegido lee al ejecutar: TextEdit por AX, Chrome por copia simulada, y sin
#      selección avisa en la ventana sin llamar al proveedor. Con Ajustes abierto, Return
#      (la tecla, no el gancho) ejecuta en VS Code y el ⌘C llega al destino.
#   6. recarga en caliente (ticket 15): un comando nuevo en commands.toml registra su atajo
#      y llega al launcher sin reiniciar, un archivo inválido mantiene la configuración anterior con su línea, y
#      el log rotativo no contiene los textos ni keys.
#      Ticket 03: el atajo de un comando con dos argumentos abre el launcher con él
#      resaltado y, con los valores, pega el resultado; sin uno de ellos no se envía.
# Ticket 08: exportar todos y uno (gancho `--exportar`); los archivos se leen como JSON.
# Ticket 05: crear un comando desde el editor (gancho `--editor`), verlo en el launcher y
#   ejecutarlo; editarlo y usar su atajo sin reiniciar; con el toml inválido, guardar falla
#   con la línea y no toca el archivo.
# Ticket 06: ⌘K → Duplicar y Eliminar, y un atajo de comando con el editor con cambios (lo ejecuta y deja el Borrador).
# Borradores (launcher-seams 02): Esc en el editor con cambios deja la fila «Borrador», que Enter
#   reabre; guardar la elimina.
# Ticket 11:
#   7. ⌘K → Copiar respuesta deja el resultado en el clipboard sin tocar el documento;
#   8. clic fuera (a Script Editor) durante el stream oculta la ventana; un atajo de
#      comando en vuelo se ignora; el atajo del launcher reabre el resultado y Return pega
#      en Script Editor, la app activa al reabrir, sin tocar TextEdit;
#   9. un comando con un resultado pendiente terminado lo descarta y arranca.
# Requiere la key en el llavero (service `zapdos`, account `anthropic`) y Accesibilidad
# concedida a Zapdos.app (el script lo comprueba y explica cómo).
#
# La latencia de apertura del launcher (p95 de 20 aperturas) va aparte: scripts/e2e-latencia.sh.
#
# Uso: ./scripts/e2e-fase2.sh [grupo…]   # sin grupos, todos; siempre en el orden del script
#   panel       panel clave, toggle, pérdida de foco y Ajustes (ticket 17); sin key ni teclas
#   arranque    Accessory e instancia única
#   pegar       atajo de comando y vista de resultado: pegar, copiar, Esc, ⌘K, clic fuera y
#               resultado pendiente
#   launcher    abrir y Esc sin efectos, elegir en TextEdit/Chrome/VS Code, Ajustes abierto,
#               sin selección
#   argumentos  atajo con argumentos y argumento vacío (ticket 03)
#   importar    importar el JSON de Raycast y sus conflictos (ticket 07)
#   exportar    exportar todos y uno (ticket 08)
#   editor      crear, editar, duplicar y eliminar comandos (tickets 05 y 06) y Borradores
#   recarga     recarga en caliente y log rotativo (ticket 15); sin key ni teclas
# `--panel` y `--recarga` siguen valiendo como alias.
set -euo pipefail
ALL="panel arranque pegar launcher argumentos importar exportar editor recarga"
SEL=" ${*:-$ALL} "; SEL=${SEL// --/ }
for g in $SEL; do
  [[ " $ALL " == *" $g "* ]] || { echo "Grupo desconocido: $g (grupos: $ALL)"; exit 1; }
done
want() { [[ "$SEL" == *" $1 "* ]]; }
# Solo panel y recarga funcionan sin key ni Accesibilidad.
NEEDS_KEY=$(for g in $SEL; do [[ $g == panel || $g == recarga ]] || echo 1; done | head -1)

cd "$(dirname "$0")/.."
PREFIX=zapdos
source scripts/lib.sh

MODEL="${MODEL:-claude-haiku-5-5}"
APP="$PWD/target/debug/bundle/macos/Zapdos.app"
BUNDLE_ID=com.voltaire405.zapdos
OUT=target/e2e2; mkdir -p "$OUT"
LOG="$PWD/$OUT/app.log"
REPORT="$OUT/resultado.md"
TOML="$PWD/$OUT/commands.toml"
FILE_LOG="$HOME/Library/Logs/$BUNDLE_ID/zapdos.log"

[[ -z "$NEEDS_KEY" ]] || require_key anthropic

# Esquema del registro de modelos (ADR-0004): sin proveedores ni `temperature`.
cat > "$TOML" <<EOF
default_model = "$MODEL"

[launcher]
hotkey = "Ctrl+Alt+K"

[[command]]
id = "mayus"
title = "Mayúsculas"
hotkey = "Ctrl+Alt+U"
keywords = ["upper"]
effort = "low"
prompt = "Devuelve exactamente el texto que sigue en mayúsculas. Sin comillas, sin puntuación añadida, sin nada más.\n\n{selection}"

[[command]]
id = "copiar"
title = "Mayúsculas al clipboard"
hotkey = "Ctrl+Alt+J"
output = "copy"
model = "$MODEL"
prompt = "Devuelve exactamente el texto que sigue en mayúsculas. Sin comillas, sin puntuación añadida, sin nada más.\n\n{selection}"

[[command]]
id = "largo"
title = "Respuesta larga"
hotkey = "Ctrl+Alt+L"
model = "$MODEL"
prompt = "Escribe un ensayo de 600 palabras sobre: {selection}"

[[command]]
id = "eco"
title = "Eco del argumento"
model = "$MODEL"
prompt = "Devuelve exactamente el texto que sigue en mayúsculas. Sin comillas, sin puntuación añadida, sin nada más.\n\n{argument}"

[[command]]
id = "dos"
title = "Dos argumentos"
hotkey = "Ctrl+Alt+D"
model = "$MODEL"
prompt = 'Escribe en mayúsculas la palabra «{argument name="primera"}» y, tras un espacio, la palabra «{argument name="segunda"}». Sin comillas, sin puntuación añadida, sin nada más.'
EOF
rm -f "$OUT/recents.json" "$OUT/drafts.json"

# Otra app como destino al reabrir: el destino se identifica por pid.
SE=com.apple.ScriptEditor2
se_doc() { # texto
  osa "tell application \"Script Editor\" to make new document with properties {contents:\"$1\"}" >/dev/null
  osa 'tell application "Script Editor" to activate' >/dev/null; wait_front "$SE" 5 || true
  select_all; sleep 0.2   # la selección no deja rastro observable
}
se_text()  { osa 'tell application "Script Editor" to get contents of front document'; }
se_close() { osa 'tell application "Script Editor" to close front document saving no' >/dev/null || true; }

# 6. Recarga en caliente y log rotativo (no necesita Accesibilidad ni la key).
check_reload() {
  say "Recarga en caliente de commands.toml"
  cp "$TOML" "$OUT/commands.orig.toml"
  alive() { pgrep -xq zapdos && echo "app viva" || echo "app muerta (¿otro e2e hizo pkill?)"; }
  local loads; loads=$(count "configuración cargada"); local launchers; launchers=$(count "→ launcher")
  cat >> "$TOML" <<'EOT'

[[command]]
id = "nuevo"
title = "Nuevo"
hotkey = "Ctrl+Alt+N"
prompt = "{selection}"
EOT
  if wait_count "configuración cargada" $((loads + 1)) 5 && grep -q "atajo Ctrl+Alt+N → nuevo" "$LOG" \
     && [[ "$(count "→ launcher")" -gt "$launchers" ]]; then
    row "Comando nuevo sin reiniciar" "✅" "$(grep 'atajo Ctrl+Alt+N' "$LOG" | tail -1)"
  else
    row "Comando nuevo sin reiniciar" "❌" "$(alive); $(tail -1 "$LOG")"
  fi
  local kept; kept=$(count "se mantiene la configuración anterior")
  printf '\n[[command]]\nid = 3\n' >> "$TOML"
  local bad; bad=$(grep -n '^id = 3$' "$TOML" | cut -d: -f1)
  loads=$(count "configuración cargada")
  if wait_count "se mantiene la configuración anterior" $((kept + 1)) 5 \
     && grep -q "línea $bad:.*se mantiene la configuración anterior" "$LOG" \
     && [[ "$(count "configuración cargada")" == "$loads" ]]; then
    row "Archivo inválido" "✅" "$(grep 'se mantiene' "$LOG" | tail -1)"
  else
    row "Archivo inválido" "❌ (esperaba la línea $bad)" "$(alive); $(tail -1 "$LOG")"
  fi
  cp "$OUT/commands.orig.toml" "$TOML"
  wait_count "configuración cargada" $((loads + 1)) 5 \
    && row "Vuelta a la config original" "✅" "" || row "Vuelta a la config original" "❌" "$(alive); $(tail -1 "$LOG")"
  local leaks; leaks=$(grep -c -i -E 'sk-ant|hola zapdos|relámpagos' "$FILE_LOG" 2>/dev/null || true)
  if [[ -s "$FILE_LOG" && "${leaks:-0}" == 0 ]]; then
    row "Log rotativo sin textos" "✅" "$FILE_LOG ($(wc -c < "$FILE_LOG" | tr -d ' ') bytes)"
  else
    row "Log rotativo sin textos" "❌" "$FILE_LOG: ${leaks:-?} coincidencias o vacío"
  fi
}

say "Compilando Zapdos.app (debug) y firmándola con «Zapdos Dev»"
[[ -d app/ui/node_modules ]] || pnpm --dir app/ui install --frozen-lockfile
(cd app && ui/node_modules/.bin/tauri build --debug --bundles app) >"$OUT/build.log" 2>&1 \
  || { tail -30 "$OUT/build.log"; exit 1; }
codesign --force --deep --sign "Zapdos Dev" "$APP" 2>/dev/null

say "Arrancando Zapdos"
stop_spike   # el spike también registra ⌃⌥U
stop_app; : > "$LOG"
KEYS="$PWD/$OUT/keys"; make_test_keys "$KEYS"
trap 'stop_app; forget_test_keys "$KEYS"' EXIT
trap 'printf "\n  ❌ el script se cortó en la línea %s: %s\n" "$LINENO" "$BASH_COMMAND"' ERR
open --env "ZAPDOS_CONFIG=$TOML" --env "ZAPDOS_TEST_KEYS_DIR=$KEYS" --stdout "$LOG" --stderr "$LOG" "$APP"
wait_count "zapdos: residente" 1 15 || { echo "Zapdos no arrancó. Log:"; cat "$LOG"; exit 1; }
# La configuración se carga en el hilo del watcher, después de `residente`.
wait_count "configuración cargada" 1 10 || { echo "Zapdos no cargó commands.toml. Log:"; cat "$LOG"; exit 1; }
if [[ -n "$NEEDS_KEY" ]] && grep -q "falta el permiso de Accesibilidad" "$LOG"; then
  cat <<EOF

Falta el permiso de Accesibilidad para Zapdos.app (paso manual, una sola vez):
  System Settings → Privacy & Security → Accessibility → activa «Zapdos»
  (si no aparece, pulsa «+» y elige $APP).
Mientras la firme «Zapdos Dev», el permiso sobrevive a las recompilaciones.
Después vuelve a ejecutar: ./scripts/e2e-fase2.sh
EOF
  exit 1
fi

printf '# E2E Fase 2 (anthropic, %s; grupos:%s) — %s\n\n| Prueba | Resultado | Detalle |\n|---|---|---|\n' "$MODEL" "${SEL% }" "$(date '+%F %T')" > "$REPORT"

# Panel (ticket 17): el hook `--icono=launcher` abre y cierra el launcher sin teclas. Va
# primero: las cuentas de `ajustes …` son desde el arranque.
if want panel; then
  open -a TextEdit; until pgrep -xq TextEdit; do sleep 0.2; done
  osa 'tell application "TextEdit" to activate' >/dev/null; wait_front com.apple.TextEdit 5 || true
  "$APP/Contents/MacOS/zapdos" --icono=launcher
  # Negativa: tras 1,5 s sigue clave (no se ocultó por pérdida de foco); no hay línea que esperar.
  if wait_key 5 && sleep 1.5 && panel_key; then
    row "Panel clave sin activar Zapdos" "✅" "$(grep '^zapdos: ventana ' "$LOG" | tail -1); frente $(frontmost)"
  else
    row "Panel clave sin activar Zapdos" "❌" "frente $(frontmost); $(grep '^zapdos: ventana ' "$LOG" | tail -2 | tr '\n' ' ')"
  fi
  "$APP/Contents/MacOS/zapdos" --icono=launcher
  if wait_hidden 3 && [[ "$(frontmost)" == com.apple.TextEdit ]]; then
    row "Toggle oculta el panel" "✅" "frente $(frontmost)"
  else
    row "Toggle oculta el panel" "❌" "frente $(frontmost); $(tail -1 "$LOG")"
  fi
  "$APP/Contents/MacOS/zapdos" --icono=launcher; wait_key 5 || true
  hidden=$(count "oculta al perder el foco")
  osa 'tell application "Finder" to activate' >/dev/null   # pérdida de foco real
  if wait_count "oculta al perder el foco" $((hidden + 1)) 3 && wait_front com.apple.finder 2; then
    row "Pérdida de foco oculta el panel" "✅" "frente $(frontmost)"
  else
    row "Pérdida de foco oculta el panel" "❌" "frente $(frontmost); $(tail -1 "$LOG")"
  fi
  osa 'tell application "TextEdit" to activate' >/dev/null; wait_front com.apple.TextEdit 5 || true
  "$APP/Contents/MacOS/zapdos" --icono=settings
  if wait_count "ajustes key=true" 1 5 && [[ "$(frontmost)" == com.apple.TextEdit ]]; then
    row "Ajustes recibe el teclado" "✅" "$(grep 'ajustes key=' "$LOG" | tail -1); frente $(frontmost)"
  else
    row "Ajustes recibe el teclado" "❌" "frente $(frontmost); $(grep 'ajustes key=' "$LOG" | tail -1)"
  fi
  # Cerrar (como Esc/⌘W) oculta; reabrir reutiliza la misma ventana y sigue siendo clave.
  "$APP/Contents/MacOS/zapdos" --settings=close
  wait_count "ajustes ocultos" 1 5 || true
  "$APP/Contents/MacOS/zapdos" --icono=settings
  if wait_count "ajustes key=true" 2 5 && [[ "$(count 'ajustes creados')" == 1 ]]; then
    row "Cerrar Ajustes oculta y reabre" "✅" "$(count 'ajustes ocultos') ocultos, $(count 'ajustes creados') creada"
  else
    row "Cerrar Ajustes oculta y reabre" "❌" "$(grep -E 'ajustes (key|ocultos|creados)' "$LOG" | tail -3 | tr '\n' ' ')"
  fi
  "$APP/Contents/MacOS/zapdos" --settings=close   # los demás grupos empiezan sin Ajustes
  wait_count "ajustes ocultos" 2 5 || true
fi

# 1. Accessory (sin Dock ni ⌘Tab) e instancia única.
if want arranque; then
policy=$(jxa "ObjC.import('AppKit'); \$.NSRunningApplication.runningApplicationsWithBundleIdentifier('$BUNDLE_ID').firstObject.activationPolicy")
row "Sin Dock ni ⌘Tab" "$([[ "$policy" == 1 ]] && echo ✅ || echo ❌)" "activationPolicy=$policy (1 = Accessory)"
others=$(count "ya hay una instancia en marcha")
one_process() { [[ "$(pgrep -x zapdos | wc -l | tr -d ' ')" == 1 ]]; }
open -n "$APP"
wait_count "ya hay una instancia en marcha" $((others + 1)) 10 || true
wait_until 5 one_process || true
n=$(pgrep -x zapdos | wc -l | tr -d ' ')
row "Instancia única" "$([[ "$n" == 1 ]] && echo ✅ || echo ❌)" "$n proceso(s) tras lanzar una segunda instancia"
fi

# 2. Return pega la respuesta sobre la selección y restaura el clipboard.
if want pegar; then
say "Atajo → vista de resultado → Return (pegar)"
clip_set; clip_fingerprint > "$OUT/clip-antes.txt"
new_doc "hola zapdos"
ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
key 32 "control down, option down"   # ⌃⌥U
if wait_count "resultado listo" $((ready + 1)) 60 && wait_key 2; then
  key 36                               # Return
  wait_count "^zapdos: app=" $((reports + 1)) 10 || true
  sleep 1.5                            # retardo de restauración del clipboard
  got=$(doc_text); rep=$(last_report)
  if [[ "$(printf '%s' "$got" | tr -d '[:space:][:punct:]')" == "HOLAZAPDOS" && "$rep" == *resultado=Pasted* ]]; then
    row "Return pega" "✅" "$rep"
  else
    row "Return pega" "❌ («${got}»)" "$rep"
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
if wait_count "resultado listo" $((ready + 1)) 60 && wait_key 2; then
  key 36
  wait_count "^zapdos: app=" $((reports + 1)) 10 || true
  got=$(doc_text); clip=$(pbpaste); rep=$(last_report)
  if [[ "$got" == "hola zapdos" && "$(printf '%s' "$clip" | tr -d '[:space:][:punct:]')" == "HOLAZAPDOS" && "$rep" == *resultado=Copied* ]]; then
    row "Return copia" "✅" "$rep"
  else
    row "Return copia" "❌ (doc «${got}», clipboard «${clip:0:40}»)" "$rep"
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
if wait_key 30; then
  sleep 2; key 53                      # Esc, con el stream ya en marcha (los deltas no salen en el log)
  wait_count "^zapdos: app=" $((reports + 1)) 70 || true
  sleep 1                              # negativa: margen para un pegado indebido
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
fi

# 5. Launcher.
launcher() { key 40 "control down, option down"; }   # ⌃⌥K
type_text() { osa "tell application \"System Events\" to keystroke \"$1\""; }
# Ticket 02: el launcher abre sin leer nada y el comando elegido lee lo que piden sus
# marcadores. Elegir una fila va por el hook `--launcher=<id>` (escribir en el panel no
# funciona con System Events, ver abajo); es el mismo canal que Enter.
pick() { "$APP/Contents/MacOS/zapdos" --launcher="$1" "${@:2}"; } # id, --arg=<nombre>=<valor>…

if want launcher; then

# Escribir en el launcher: las teclas simuladas por System Events no llegan al campo de
# búsqueda del panel no activante (con el teclado real sí; verificado a mano el 2026-11-07).
# Se ejecutan solo con LAUNCHER_TYPING=1; por defecto quedan como verificación manual.
if [[ -n "${LAUNCHER_TYPING:-}" ]]; then
say "Launcher → «upp» → Return → Return (pegar)"
clip_set; clip_fingerprint > "$OUT/clip-antes.txt"
new_doc "hola zapdos"
opened=$(count "launcher visible_ms"); ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
launcher
if wait_count "launcher visible_ms" $((opened + 1)) 5 && wait_key 3; then
  type_text upp; sleep 0.3; key 36   # Return ejecuta «Mayúsculas»
  if wait_count "resultado listo" $((ready + 1)) 60; then
    key 36                           # Return pega
    wait_count "^zapdos: app=" $((reports + 1)) 10 || true
    sleep 1.5                        # retardo de restauración del clipboard
  fi
  got=$(doc_text); rep=$(last_report)
  if [[ "$(printf '%s' "$got" | tr -d '[:space:][:punct:]')" == "HOLAZAPDOS" && "$rep" == *resultado=Pasted* ]]; then
    row "Launcher pega" "✅" "$rep"
  else
    row "Launcher pega" "❌ («${got}»)" "$rep"
  fi
else
  row "Launcher pega" "❌" "el launcher no apareció con foco (frente: $(frontmost)); $(tail -1 "$LOG")"
fi
close_doc
clip_intact "Clipboard tras el launcher"
if grep -q '"mayus"' "$OUT/recents.json" 2>/dev/null; then
  row "Uso reciente" "✅" "$(cat "$OUT/recents.json")"
else
  row "Uso reciente" "❌" "sin $OUT/recents.json con «mayus»"
fi

say "Launcher → «eco» → Tab → argumento → Return → Return"
new_doc ""
ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
launcher
if wait_key 5; then
  type_text eco; sleep 0.3; key 48; type_text "hola zapdos"; key 36   # Tab, argumento, Return
  if wait_count "resultado listo" $((ready + 1)) 60; then
    key 36
    wait_count "^zapdos: app=" $((reports + 1)) 10 || true
    sleep 1                          # retardo de restauración del clipboard
  fi
  got=$(doc_text); rep=$(last_report)
  if [[ "$(printf '%s' "$got" | tr -d '[:space:][:punct:]')" == "HOLAZAPDOS" && "$rep" == *marcadores=Argument* ]]; then
    row "Argumento tras Tab" "✅" "$rep"
  else
    row "Argumento tras Tab" "❌ («${got}»)" "$rep"
  fi
else
  row "Argumento tras Tab" "❌" "el launcher no tomó el foco; $(tail -1 "$LOG")"
fi
close_doc

else
  row "Launcher: escribir y pegar" "⏭️ manual" "TESTING.md → Fase 2: launcher con el teclado real"
fi
keys_sent() { count "evento de teclado simulado"; } # hook de depuración en `post_cmd`

say "Launcher: abrir y cerrar con Esc no toca el clipboard ni publica teclas"
new_doc "abrir y cerrar"
clip_set; clip_fingerprint > "$OUT/clip-antes.txt"
sent=$(keys_sent); esc=0
for _ in 1 2; do
  launcher; wait_key 3 || true
  sleep 0.3; key 53                   # Esc, con el campo ya enfocado (el foco del campo no sale en el log)
  if wait_hidden 2; then esc=$((esc + 1)); else launcher; wait_hidden 2 || true; fi
  sleep 0.3                           # sin línea que esperar entre cerrar y reabrir
done
got=$(doc_text)
if [[ "$(keys_sent)" == "$sent" && "$got" == "abrir y cerrar" && $esc == 2 ]]; then
  row "Abrir y Esc sin efectos" "✅" "2/2 cerrados con Esc, 0 eventos de teclado, documento intacto"
else
  row "Abrir y Esc sin efectos" "❌" "Esc cerró $esc/2; eventos $(( $(keys_sent) - sent )); doc «${got}»"
fi
close_doc
clip_intact "Clipboard tras abrir y Esc"

VSCODE=com.microsoft.VSCode
PAGE="$PWD/$OUT/zapdos.html"
printf '<title>zapdos</title><textarea autofocus cols=40>hola zapdos</textarea>' > "$PAGE"
chrome_loaded() { [[ "$(osa 'tell application "Google Chrome" to get loading of active tab of front window')" == false ]]; }
chrome_page() {
  open -a "Google Chrome" "file://$PAGE"; wait_front com.google.Chrome 15 || true; wait_until 10 chrome_loaded || true
  select_all; sleep 0.2   # la selección no deja rastro observable
}
chrome_close() { osa 'tell application "Google Chrome" to close active tab of front window' >/dev/null || true; }
vscode_shows() { osa "tell application \"System Events\" to get name of front window of (first process whose bundle identifier is \"$VSCODE\")" 2>/dev/null | grep -q vscode.txt; }
vscode_file() { # abre $OUT/vscode.txt («hola zapdos») con todo seleccionado
  printf 'hola zapdos' > "$OUT/vscode.txt"
  open -a "Visual Studio Code" "$PWD/$OUT/vscode.txt"; wait_front "$VSCODE" 30 || true; wait_until 15 vscode_shows || true
  select_all; sleep 0.2   # la selección no deja rastro observable
}

# Elegir un comando con {selection}: TextEdit por AX y Chrome por copia simulada.
launch_and_paste() { # nombre, estrategia esperada, orden que lee el texto final
  local ready reports got rep
  ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
  launcher
  if wait_key 3; then
    pick mayus
    if wait_count "resultado listo" $((ready + 1)) 60 && wait_key 3; then
      key 36                           # Return pega
      wait_count "^zapdos: app=" $((reports + 1)) 10 || true
      sleep 1.5                        # retardo de restauración del clipboard
    fi
    rep=$(last_report)
    clip_intact "Clipboard tras el launcher ($1)"
    got=$("$3")
    if [[ "$(printf '%s' "$got" | tr -d '[:space:][:punct:]')" == "HOLAZAPDOS" && "$rep" == *"estrategia=$2"*resultado=Pasted* ]]; then
      row "Launcher pega ($1)" "✅" "$rep"
    else
      row "Launcher pega ($1)" "❌ («${got:0:40}»)" "$rep"
    fi
  else
    row "Launcher pega ($1)" "❌" "el launcher no apareció con foco (frente: $(frontmost)); $(tail -1 "$LOG")"
  fi
}
# Tras comprobar el clipboard: el texto del campo enfocado, copiado a mano.
clip_has_text() { [[ -n "$(pbpaste)" ]]; }
field_text() {
  printf '' | pbcopy; select_all; sleep 0.2   # la selección no deja rastro observable
  osa 'tell application "System Events" to keystroke "c" using command down'; wait_until 2 clip_has_text || true; pbpaste
}

say "Launcher → «mayus» en TextEdit (AX)"
new_doc "hola zapdos"; clip_set; clip_fingerprint > "$OUT/clip-antes.txt"
launch_and_paste TextEdit ax doc_text
close_doc
# Chrome expone aquí la selección por AX (sondeado el 2026-11-07); VS Code no, así que
# ejerce la copia simulada: ocultar la ventana, ⌘C en el destino y restaurar el clipboard.
say "Launcher → «mayus» en Chrome"
chrome_page; clip_set; clip_fingerprint > "$OUT/clip-antes.txt"
launch_and_paste Chrome "" field_text
chrome_close
say "Launcher → «mayus» en VS Code (copia simulada)"
vscode_running=$(osa "application id \"$VSCODE\" is running")
vscode_file
clip_set; clip_fingerprint > "$OUT/clip-antes.txt"
launch_and_paste "VS Code" copia_simulada field_text
# Deshacer el pegado deja el archivo sin cambios: ⌘W lo cierra sin preguntar.
osa 'tell application "System Events" to keystroke "z" using command down' >/dev/null; sleep 0.3   # deshacer no deja rastro observable
osa 'tell application "System Events" to keystroke "w" using command down' >/dev/null
# Con Ajustes abierto detrás, la fila se elige con la tecla Return (no con el gancho):
# al ocultarse el launcher, AppKit daba la ventana clave a Ajustes y el ⌘C acababa ahí
# (beep, `Empty(Selection)` tras 300 ms). Return toma la primera fila: «mayus», reciente.
say "Launcher → Return real en VS Code con Ajustes abierto"
vscode_file
opened=$(count "ajustes key=true"); "$APP/Contents/MacOS/zapdos" --settings=open
wait_count "ajustes key=true" $((opened + 1)) 5 || true
ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
launcher
if wait_key 3 && grep "launcher filas=" "$LOG" | tail -1 | grep -q 'filas=mayus,'; then
  key 36                               # Return elige «mayus»
  if wait_count "resultado listo" $((ready + 1)) 60 && wait_key 3; then
    key 36                             # Return pega
    wait_count "^zapdos: app=" $((reports + 1)) 10 || true
    sleep 1.5                          # retardo de restauración del clipboard
  fi
  rep=$(last_report); got=$(field_text)
  if [[ "$(printf '%s' "$got" | tr -d '[:space:][:punct:]')" == "HOLAZAPDOS" && "$rep" == *estrategia=copia_simulada*resultado=Pasted* ]]; then
    row "Return con Ajustes abierto" "✅" "$rep"
  else
    row "Return con Ajustes abierto" "❌ («${got:0:40}»)" "$rep"
  fi
else
  row "Return con Ajustes abierto" "❌" "el launcher no apareció con foco y «mayus» primero; $(grep 'launcher filas=' "$LOG" | tail -1)"
fi
osa 'tell application "System Events" to keystroke "z" using command down' >/dev/null; sleep 0.3   # deshacer no deja rastro observable
osa 'tell application "System Events" to keystroke "w" using command down' >/dev/null
"$APP/Contents/MacOS/zapdos" --settings=close
[[ "$vscode_running" == true ]] || osa 'tell application "Visual Studio Code" to quit' >/dev/null || true

say "Launcher → «mayus» sin texto seleccionado"
new_doc ""
ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
launcher
if wait_key 3; then
  pick mayus
  wait_count "^zapdos: app=" $((reports + 1)) 10 || true
  rep=$(last_report)
  # El aviso sale en la ventana, como «Configura tu key», y Esc la cierra.
  if [[ "$rep" == *"resultado=Empty(Selection)"* && "$rep" != *llm_ms=* && "$(count "resultado listo")" == "$ready" ]] && wait_key 3; then
    key 53
    if wait_hidden 2; then row "Sin selección avisa" "✅" "aviso en la ventana; $rep"
    else row "Sin selección avisa" "❌" "Esc no cerró el aviso; $rep"; fi
  else
    row "Sin selección avisa" "❌" "sin aviso en la ventana; $rep"
  fi
else
  row "Sin selección avisa" "❌" "el launcher no apareció con foco; $(tail -1 "$LOG")"
fi
close_doc
fi

# Ticket 03: el atajo de un comando con argumentos abre el launcher con él resaltado; los
# valores llegan por el hook (`--arg`), el mismo canal que Enter con los campos rellenos.
if want argumentos; then
say "Atajo de «dos» → launcher resaltado → dos argumentos → Return"
new_doc ""
ready=$(count "resultado listo"); reports=$(count "^zapdos: app="); opened=$(count "resaltado=dos")
key 2 "control down, option down"    # ⌃⌥D
if wait_count "resaltado=dos" $((opened + 1)) 5 && wait_key 3; then
  row "Atajo con argumentos" "✅" "$(grep 'resaltado=dos' "$LOG" | tail -1)"
  pick dos --arg=primera=hola --arg=segunda=zapdos
  if wait_count "resultado listo" $((ready + 1)) 60 && wait_key 3; then
    key 36                             # Return pega
    wait_count "^zapdos: app=" $((reports + 1)) 10 || true
    sleep 1                            # retardo de restauración del clipboard
  fi
  got=$(doc_text); rep=$(last_report)
  if [[ "$(printf '%s' "$got" | tr -d '[:space:][:punct:]')" == "HOLAZAPDOS" && "$rep" == *resultado=Pasted*marcadores=Argument,Argument* ]]; then
    row "Dos argumentos pegan" "✅" "$rep"
  else
    row "Dos argumentos pegan" "❌ («${got}»)" "$rep"
  fi
else
  row "Atajo con argumentos" "❌" "sin «resaltado=dos» con foco; $(tail -1 "$LOG")"
fi
close_doc

say "Launcher → «dos» sin el primer argumento"
new_doc ""
ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
launcher
if wait_key 3; then
  pick dos --arg=segunda=zapdos
  wait_count "^zapdos: app=" $((reports + 1)) 10 || true
  rep=$(last_report)
  if [[ "$rep" == *'resultado=Empty(Argument('*'"primera"'* && "$rep" != *llm_ms=* && "$(count "resultado listo")" == "$ready" && -z "$(doc_text)" ]]; then
    row "Argumento vacío no envía" "✅" "$rep"
    wait_key 3 && key 53; wait_hidden 2 || true   # Esc cierra el aviso
  else
    row "Argumento vacío no envía" "❌" "$rep"
  fi
else
  row "Argumento vacío no envía" "❌" "el launcher no apareció con foco; $(tail -1 "$LOG")"
fi
close_doc
fi

# Ticket 07: importar el JSON de Raycast del usuario. El hook `--importar=<ruta>` sustituye
# al panel de abrir archivo y `--conflicto=<reemplazar|ambos|omitir>` a la pregunta.
import_json() { # ruta, conflicto, patrón esperado en el log
  local n; n=$(count "^zapdos: importación ")
  "$APP/Contents/MacOS/zapdos" --importar="$1" --conflicto="$2"
  wait_count "^zapdos: importación " $((n + 1)) 10 || true
  grep '^zapdos: importación ' "$LOG" | tail -1 | grep -q "$3"
}
if want importar; then
say "Importar improve-writing.json y ejecutarlo desde el launcher"
SAMPLE="$PWD/crates/zapdos-core/fixtures/improve-writing.json"
loads=$(count "configuración cargada")
if import_json "$SAMPLE" omitir "importados=1 reemplazados=0 omitidos=0 predeterminado=1 avisos=1" \
   && grep -q '^id = "improve-writing"' "$TOML" && grep -q '^title = "Improve Writing"' "$TOML"; then
  row "Importar el ejemplo" "✅" "$(grep '^zapdos: importación ' "$LOG" | tail -1)"
else
  row "Importar el ejemplo" "❌" "$(grep '^zapdos: importación ' "$LOG" | tail -1); $(tail -1 "$LOG")"
fi
# La importación recarga la configuración antes de escribir su línea en el log.
wait_count "configuración cargada" $((loads + 1)) 5 || true
new_doc "hola zapdos, esto es una prueva de redaccion"
ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
launcher
if wait_key 3; then
  pick improve-writing
  if wait_count "resultado listo" $((ready + 1)) 60 && wait_key 3; then
    key 36                             # Return pega (outputBehavior open-in-raycast → Pegar)
    wait_count "^zapdos: app=" $((reports + 1)) 10 || true
    sleep 1.5                          # retardo de restauración del clipboard
  fi
  got=$(doc_text); rep=$(last_report)
  if [[ "$rep" == *resultado=Pasted* && -n "$got" && "$got" != "hola zapdos, esto es una prueva de redaccion" ]]; then
    row "Ejecutar el importado" "✅" "«${got:0:40}» — $rep"
  else
    row "Ejecutar el importado" "❌ («${got:0:40}»)" "$rep"
  fi
else
  row "Ejecutar el importado" "❌" "el launcher no apareció con foco; $(tail -1 "$LOG")"
fi
close_doc
cp "$TOML" "$OUT/antes-de-conflictos.toml"
if import_json "$SAMPLE" omitir "importados=0 reemplazados=0 omitidos=1" && cmp -s "$TOML" "$OUT/antes-de-conflictos.toml"; then
  row "Conflicto: omitir" "✅" "commands.toml sin cambios"
else
  row "Conflicto: omitir" "❌" "$(grep '^zapdos: importación ' "$LOG" | tail -1)"
fi
if import_json "$SAMPLE" ambos "importados=1 reemplazados=0 omitidos=0" \
   && grep -q '^title = "Improve Writing (2)"' "$TOML" && grep -q '^id = "improve-writing-2"' "$TOML"; then
  row "Conflicto: conservar ambos" "✅" "«Improve Writing (2)»"
else
  row "Conflicto: conservar ambos" "❌" "$(grep '^zapdos: importación ' "$LOG" | tail -1)"
fi
if import_json "$SAMPLE" reemplazar "importados=0 reemplazados=1 omitidos=0" \
   && [[ "$(grep -c '^title = "Improve Writing' "$TOML")" == 2 ]]; then
  row "Conflicto: reemplazar" "✅" "$(grep '^zapdos: importación ' "$LOG" | tail -1)"
else
  row "Conflicto: reemplazar" "❌" "$(grep '^zapdos: importación ' "$LOG" | tail -1)"
fi
cp "$TOML" "$OUT/antes-del-error.toml"
printf '[{"title": "Bien", "prompt": "{selection}"}, {"prompt": "sin título"}]' > "$OUT/sin-title.json"
printf '[{"title": ' > "$OUT/invalido.json"
if import_json "$PWD/$OUT/sin-title.json" omitir "rechazada" && import_json "$PWD/$OUT/invalido.json" omitir "rechazada" \
   && cmp -s "$TOML" "$OUT/antes-del-error.toml"; then
  row "Importar JSON inválido" "✅" "rechazados sin title y JSON roto; commands.toml sin cambios"
else
  row "Importar JSON inválido" "❌" "$(grep '^zapdos: importación ' "$LOG" | tail -1)"
fi
fi

# 7. ⌘K → Copiar respuesta (grupo pegar, 2.ª parte: va aquí por el orden de los recientes).
if want pegar; then
say "⌘K → Copiar respuesta"
new_doc "hola zapdos"
ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
key 32 "control down, option down"   # ⌃⌥U
if wait_count "resultado listo" $((ready + 1)) 60 && wait_key 2; then
  key 40 "command down"; sleep 0.3     # ⌘K (abrir el menú no sale en el log)
  key 125; sleep 0.2; key 36           # ↓ (Copiar respuesta) y Return
  wait_count "^zapdos: app=" $((reports + 1)) 10 || true
  got=$(doc_text); clip=$(pbpaste); rep=$(last_report)
  if [[ "$got" == "hola zapdos" && "$(printf '%s' "$clip" | tr -d '[:space:][:punct:]')" == "HOLAZAPDOS" && "$rep" == *resultado=Copied* ]]; then
    row "⌘K Copiar respuesta" "✅" "$rep"
  else
    row "⌘K Copiar respuesta" "❌ (doc «${got}», clipboard «${clip:0:40}»)" "$rep"
  fi
else
  row "⌘K Copiar respuesta" "❌" "la vista de resultado no apareció con foco (frente: $(frontmost)); $(tail -1 "$LOG")"
fi
close_doc

# 8. Clic fuera durante el stream → pendiente; atajo en vuelo ignorado; el launcher reabre.
say "Clic fuera durante el stream y reabrir con el atajo del launcher"
new_doc "los relámpagos"
ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
key 37 "control down, option down"   # ⌃⌥L
if wait_key 30; then
  sleep 1                              # que el stream corra: los deltas no salen en el log
  hidden=$(count "oculta al perder el foco")
  se_doc "destino"                     # activar otra app = clic fuera
  ignored=$(count "atajo ignorado")
  key 32 "control down, option down"   # ⌃⌥U en vuelo
  wait_count "atajo ignorado" $((ignored + 1)) 3 || true
  if [[ "$(count "oculta al perder el foco")" -gt "$hidden" && "$(count "atajo ignorado")" -gt "$ignored" && "$(count "^zapdos: app=")" == "$reports" ]]; then
    row "Atajo en vuelo ignorado" "✅" "ventana oculta, stream sigue, sin nueva Invocación"
  else
    row "Atajo en vuelo ignorado" "❌" "ocultas=$hidden; $(tail -2 "$LOG" | tr '\n' ' ')"
  fi
  wait_count "resultado listo" $((ready + 1)) 90 || true
  launcher                             # reabre el resultado pendiente
  if wait_key 5; then
    sleep 0.5; key 36                  # la vista lista para Return no sale en el log
    wait_count "^zapdos: app=" $((reports + 1)) 10 || true
    sleep 1.5                          # retardo de restauración del clipboard
    front=$(frontmost); got=$(se_text); first=$(doc_text); rep=$(last_report)
    if [[ "$front" == "$SE" && "$got" != "destino" && ${#got} -gt 100 && "$first" == "los relámpagos" && "$rep" == *resultado=Pasted* ]]; then
      row "Reabrir y pegar" "✅" "pegó en Script Editor (activa al reabrir); $rep"
    else
      row "Reabrir y pegar" "❌ (frente $front, Script Editor «${got:0:40}», TextEdit «${first:0:40}»)" "$rep"
    fi
  else
    row "Reabrir y pegar" "❌" "el launcher no reabrió la vista (frente: $(frontmost)); $(tail -1 "$LOG")"
  fi
  se_close
else
  row "Reabrir y pegar" "❌" "la vista de resultado no tomó el foco; $(tail -1 "$LOG")"
fi
close_doc

# 9. Un comando con un resultado pendiente terminado lo descarta.
say "Comando nuevo con un resultado pendiente"
new_doc "hola zapdos"
ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
key 32 "control down, option down"   # ⌃⌥U
if wait_count "resultado listo" $((ready + 1)) 60; then
  osa 'tell application "TextEdit" to activate' >/dev/null; wait_front com.apple.TextEdit 5 || true; select_all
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
fi

# Ticket 08: exportar todos y uno. El hook `--exportar=<ruta>` (con `--comando=<id>`)
# sustituye al panel de guardar.
export_json() { # ruta, patrón esperado en el log, --comando=<id>…
  local n; n=$(count "^zapdos: exportación ")
  "$APP/Contents/MacOS/zapdos" --exportar="$1" "${@:3}"
  wait_count "^zapdos: exportación " $((n + 1)) 10 || true
  grep '^zapdos: exportación ' "$LOG" | tail -1 | grep -q "$2"
}
json_titles() { python3 -c 'import json,sys; print("|".join(c["title"] for c in json.load(open(sys.argv[1]))))' "$1"; }
if want exportar; then
say "Exportar todos y uno"
rm -f "$OUT/exportados.json" "$OUT/uno.json"
total=$(grep -c '^\[\[command\]\]' "$TOML")
if export_json "$PWD/$OUT/exportados.json" "comandos=$total$" && [[ "$(json_titles "$OUT/exportados.json" | tr '|' '\n' | wc -l | tr -d ' ')" == "$total" ]]; then
  row "Exportar todos" "✅" "$total comandos: $(json_titles "$OUT/exportados.json" | cut -c1-60)"
else
  row "Exportar todos" "❌" "$(grep '^zapdos: exportación ' "$LOG" | tail -1)"
fi
if export_json "$PWD/$OUT/uno.json" "comandos=1$" --comando=copiar \
   && [[ "$(json_titles "$OUT/uno.json")" == "Mayúsculas al clipboard" ]] && grep -q '"output": "copy"' "$OUT/uno.json"; then
  row "Exportar uno" "✅" "$(tr -d '\n' < "$OUT/uno.json" | cut -c1-80)"
else
  row "Exportar uno" "❌" "$(grep '^zapdos: exportación ' "$LOG" | tail -1)"
fi
fi

# Ticket 05: crear, ejecutar y editar un comando, y guardar con el toml inválido. Guardar va
# por el gancho `--editor=<new|id>:<json>`, el mismo camino que ⌘Enter en el editor (escribir
# en el panel no llega con System Events); el launcher se reabre con la config nueva.
check_editor() {
  say "Editor de comandos: crear, ejecutar, editar y su atajo sin reiniciar"
  cp "$TOML" "$OUT/commands.orig.toml"
  editor() { "$APP/Contents/MacOS/zapdos" "--editor=$1"; }
  local prompt='Devuelve exactamente el texto que sigue en mayúsculas. Sin comillas, sin puntuación añadida, sin nada más.\n\n{selection}'
  local paste='{"title":"Gritar","prompt":"'$prompt'","model":null,"effort":"low","output":"paste","hotkey":null}'
  local copy='{"title":"Gritar al clipboard","prompt":"'$prompt'","model":"'$MODEL'","effort":null,"output":"copy","hotkey":"Ctrl+Alt+G"}'
  local saved rows ready reports got clip rep
  new_doc "hola zapdos"
  saved=$(count "comando guardado"); rows=$(count "launcher filas=")
  launcher; wait_key 3 || true
  editor "new:$paste"
  if wait_count "comando guardado id=gritar$" $((saved + 1)) 5 && wait_count "launcher filas=" $((rows + 1)) 5 \
     && grep "launcher filas=" "$LOG" | tail -1 | grep -q 'gritar.*zapdos:crear' && wait_key 3; then
    row "Crear y verlo en el launcher" "✅" "$(grep 'launcher filas=' "$LOG" | tail -1)"
    ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
    pick gritar
    if wait_count "resultado listo" $((ready + 1)) 60 && wait_key 3; then
      key 36
      wait_count "^zapdos: app=" $((reports + 1)) 10 || true
      sleep 1.5                        # retardo de restauración del clipboard
    fi
    got=$(doc_text); rep=$(last_report)
    if [[ "$(printf '%s' "$got" | tr -d '[:space:][:punct:]')" == "HOLAZAPDOS" && "$rep" == *resultado=Pasted* ]]; then
      row "Ejecutar el comando creado" "✅" "$rep"
    else
      row "Ejecutar el comando creado" "❌ («${got:0:40}»)" "$rep"
    fi
  else
    row "Crear y verlo en el launcher" "❌" "$(grep -E 'comando (guardado|sin guardar)|launcher filas=' "$LOG" | tail -2 | tr '\n' ' ')"
  fi
  close_doc

  # ⌘K → Editar sobre el comando (el más reciente, primero) abre su editor; Esc (tecla real)
  # sin cambios vuelve al launcher. Las teclas del launcher van por `--launcher-key`.
  local opened editors; opened=$(count "launcher visible_ms"); editors=$(count "editor id=gritar")
  launcher
  if wait_count "launcher visible_ms" $((opened + 1)) 5 && wait_key 3; then
    "$APP/Contents/MacOS/zapdos" --launcher-key=Meta+k; sleep 0.3   # la tecla del menú no sale en el log
    # Ejecutar y Ejecutar sin acción van antes: Editar es la tercera.
    for _ in 1 2; do "$APP/Contents/MacOS/zapdos" --launcher-key=ArrowDown; sleep 0.3; done
    "$APP/Contents/MacOS/zapdos" --launcher-key=Enter
    if wait_count "editor id=gritar" $((editors + 1)) 5; then
      # Clic fuera oculta el panel; el atajo del launcher cierra el editor sin cambios y abre la
      # búsqueda (launcher-seams 03): ni vuelve al editor ni deja Borrador.
      local blurred; blurred=$(count "oculta al perder el foco")
      osa 'tell application "Finder" to activate' >/dev/null
      wait_count "oculta al perder el foco" $((blurred + 1)) 3 || true
      launcher
      if wait_count "launcher visible_ms" $((opened + 2)) 5 && [[ "$(count "editor id=")" == $((editors + 1)) ]] \
         && [[ ! -s "$OUT/drafts.json" || "$(cat "$OUT/drafts.json")" == "[]" ]]; then
        row "El atajo abre la búsqueda con el editor sin cambios" "✅" "$(grep 'launcher visible_ms' "$LOG" | tail -1)"
      else
        row "El atajo abre la búsqueda con el editor sin cambios" "❌" "$(grep -E 'launcher visible_ms|editor id=' "$LOG" | tail -2 | tr '\n' ' ')"
      fi
      # ⌘K → Editar otra vez y Esc: vuelve al launcher.
      wait_key 3 || true
      "$APP/Contents/MacOS/zapdos" --launcher-key=Meta+k; sleep 0.3
      for _ in 1 2; do "$APP/Contents/MacOS/zapdos" --launcher-key=ArrowDown; sleep 0.3; done
      "$APP/Contents/MacOS/zapdos" --launcher-key=Enter
      wait_count "editor id=gritar" $((editors + 2)) 5 || true
      sleep 0.5; key 53                  # Esc (el editor listo para Esc no sale en el log)
      if wait_count "launcher visible_ms" $((opened + 3)) 5; then
        row "⌘K → Editar y Esc" "✅" "$(grep 'editor id=' "$LOG" | tail -1)"
      else
        row "⌘K → Editar y Esc" "❌" "Esc no volvió al launcher; $(tail -1 "$LOG")"
      fi
    else
      row "⌘K → Editar y Esc" "❌" "no se abrió el editor; $(tail -1 "$LOG")"
    fi
    wait_key 3 || true; pick close; wait_hidden 2 || true
  else
    row "⌘K → Editar y Esc" "❌" "el launcher no apareció con foco; $(tail -1 "$LOG")"
  fi

  # Editarlo: copiar en vez de pegar y un atajo propio, sin reiniciar.
  new_doc "hola zapdos"
  saved=$(count "comando guardado id=gritar$")
  editor "gritar:$copy"
  wait_count "comando guardado id=gritar$" $((saved + 1)) 5 || true
  wait_key 3 || true; pick close; wait_hidden 2 || true   # guardar reabre el launcher
  osa 'tell application "TextEdit" to activate' >/dev/null; wait_front com.apple.TextEdit 5 || true; select_all
  ready=$(count "resultado listo"); reports=$(count "^zapdos: app=")
  if grep -q "atajo Ctrl+Alt+G → gritar" "$LOG"; then
    key 5 "control down, option down"   # ⌃⌥G
    if wait_count "resultado listo" $((ready + 1)) 60 && wait_key 3; then
      key 36
      wait_count "^zapdos: app=" $((reports + 1)) 10 || true
    fi
    got=$(doc_text); clip=$(pbpaste); rep=$(last_report)
    if [[ "$got" == "hola zapdos" && "$(printf '%s' "$clip" | tr -d '[:space:][:punct:]')" == "HOLAZAPDOS" && "$rep" == *resultado=Copied* ]]; then
      row "Editar: copia y su atajo" "✅" "$rep"
    else
      row "Editar: copia y su atajo" "❌ (doc «${got}», clipboard «${clip:0:40}»)" "$rep"
    fi
  else
    row "Editar: copia y su atajo" "❌" "sin «atajo Ctrl+Alt+G → gritar»; $(grep -E 'comando (guardado|sin guardar)' "$LOG" | tail -1)"
  fi
  close_doc

  # Con el toml inválido en disco, guardar falla con la línea y no toca el archivo.
  printf '\n[[command]]\nid = 3\n' >> "$TOML"
  local bad sum failed; bad=$(grep -n '^id = 3$' "$TOML" | cut -d: -f1); sum=$(shasum "$TOML")
  wait_count "línea $bad:.*se mantiene la configuración anterior" 1 5 || true
  failed=$(count "comando sin guardar")
  editor "gritar:$paste"
  if wait_count "comando sin guardar: commands.toml, línea $bad:" $((failed + 1)) 5 && [[ "$(shasum "$TOML")" == "$sum" ]]; then
    row "Guardar con el toml inválido" "✅" "$(grep 'comando sin guardar' "$LOG" | tail -1)"
  else
    row "Guardar con el toml inválido" "❌ (esperaba la línea $bad)" "$(grep 'comando sin guardar' "$LOG" | tail -1)"
  fi
  local loads; loads=$(count "configuración cargada")
  cp "$OUT/commands.orig.toml" "$TOML"
  wait_count "configuración cargada" $((loads + 1)) 5 || true
}

# Ticket 06: con el editor abierto y cambios sin guardar, un atajo de comando lo ejecuta y deja
# el Borrador (launcher-seams 03); ⌘K → Duplicar abre una copia «… (copia)» sin atajo, y
# ⌘K → Eliminar (confirmado) lo quita del launcher y del toml y su atajo deja de hacer nada.
# Las teclas van por `--launcher-key` y `--editor-key`, y los campos por `--editor-set`.
check_duplicate_delete() {
  say "Duplicar y eliminar desde ⌘K; atajo de comando con el editor sin guardar"
  cp "$TOML" "$OUT/commands.orig.toml"
  local z="$APP/Contents/MacOS/zapdos"
  lk() { "$z" "--launcher-key=$1"; sleep 0.3; }   # las teclas del panel no salen en el log
  ek() { "$z" "--editor-key=$1"; sleep 0.3; }
  last_rows() { grep 'launcher filas=' "$LOG" | tail -1 | sed 's/.*filas=//' | tr ',' '\n'; }
  highlight() { # id: baja hasta su fila en el launcher recién abierto
    local i n; i=$(last_rows | grep -nx "$1" | cut -d: -f1)
    [[ -n "$i" ]] || return 1
    for ((n = 1; n < i; n++)); do lk ArrowDown; done
  }
  field() { # id, campo: el valor en el toml (o «-» si no está)
    python3 -c 'import tomllib,sys; c=[x for x in tomllib.load(open(sys.argv[1],"rb")).get("command",[]) if x["id"]==sys.argv[2]]; print(c[0].get(sys.argv[3],"-") if c else "sin comando")' "$TOML" "$1" "$2"
  }
  local opened editors saved ignored ready reports loads rows
  pick close; wait_hidden 2 || true            # guardar con el toml inválido reabrió el launcher
  new_doc "hola zapdos"
  opened=$(count "launcher visible_ms"); editors=$(count "editor id=mayus")
  launcher
  if wait_count "launcher visible_ms" $((opened + 1)) 5 && wait_key 3 && highlight mayus; then
    lk Meta+k; lk ArrowDown; lk ArrowDown; lk Enter   # ⌘K → Editar (la tercera)
    wait_count "editor id=mayus" $((editors + 1)) 5 || true
    "$z" '--editor-set={"title":"Mayúsculas cambiado"}'; sleep 0.5   # rellenar el campo no sale en el log
    ready=$(count "resultado listo")
    key 32 "control down, option down"        # ⌃⌥U: ejecuta el comando aunque el editor tenga cambios
    if wait_count "resultado listo" $((ready + 1)) 60 && grep -q "Mayúsculas cambiado" "$OUT/drafts.json" 2>/dev/null; then
      row "Atajo de comando con el editor sin guardar" "✅" "ejecutó y dejó el Borrador; $(grep 'resultado listo' "$LOG" | tail -1)"
    else
      row "Atajo de comando con el editor sin guardar" "❌" "$(grep -E 'atajo ignorado|resultado listo' "$LOG" | tail -2 | tr '\n' ' '); $(head -c 200 "$OUT/drafts.json" 2>/dev/null)"
    fi
    # El Borrador queda arriba del launcher: Esc descarta el resultado, se retoma y ⌘Enter lo guarda.
    wait_key 2 || true; key 53; wait_hidden 3 || true
    opened=$(count "launcher visible_ms"); editors=$(count "editor id=mayus"); saved=$(count "comando guardado id=mayus$")
    launcher
    if wait_count "launcher visible_ms" $((opened + 1)) 5 && wait_key 3 && [[ "$(last_rows | head -1)" == "borrador:mayus" ]]; then
      lk Enter
      wait_count "editor id=mayus" $((editors + 1)) 5 || true
      rows=$(count "launcher filas=")
      ek Meta+Enter
      wait_count "comando guardado id=mayus$" $((saved + 1)) 5 && [[ "$(field mayus title)" == "Mayúsculas cambiado" ]] \
        || row "Atajo de comando con el editor sin guardar" "❌" "el Borrador no se guardó; $(grep -E 'comando (guardado|sin guardar)' "$LOG" | tail -1)"
    else
      row "Atajo de comando con el editor sin guardar" "❌" "el Borrador no abrió el launcher; $(grep 'launcher filas=' "$LOG" | tail -1)"
    fi
  else
    row "Atajo de comando con el editor sin guardar" "❌" "el launcher no apareció con «mayus»; $(tail -1 "$LOG")"
  fi

  # Guardar reabrió el launcher: ⌘K → Duplicar y ⌘Enter sin tocar nada.
  local copy=mayusculas-cambiado-copia
  editors=$(count "editor id=nuevo copia=mayus"); saved=$(count "comando guardado id=$copy$")
  if wait_count "launcher filas=" $((rows + 1)) 5 && wait_key 3 && highlight mayus; then
    lk Meta+k; for _ in 1 2 3; do lk ArrowDown; done; lk Enter   # ⌘K → Duplicar (la cuarta)
    wait_count "editor id=nuevo copia=mayus" $((editors + 1)) 5 || true
    rows=$(count "launcher filas=")
    ek Meta+Enter
    if wait_count "comando guardado id=$copy$" $((saved + 1)) 5 && [[ "$(field $copy title)" == "Mayúsculas cambiado (copia)" \
         && "$(field $copy hotkey)" == "-" && "$(field $copy keywords)" == "['upper']" ]] \
       && wait_count "launcher filas=" $((rows + 1)) 5 && last_rows | grep -qx "$copy"; then
      row "Duplicar: «(copia)» sin atajo" "✅" "$(grep 'launcher filas=' "$LOG" | tail -1)"
    else
      row "Duplicar: «(copia)» sin atajo" "❌" "título «$(field $copy title)», atajo «$(field $copy hotkey)»; $(grep 'comando guardado' "$LOG" | tail -1)"
    fi
  else
    row "Duplicar: «(copia)» sin atajo" "❌" "el launcher no volvió con «mayus»; $(tail -1 "$LOG")"
  fi

  # ⌘K → Eliminar (la sexta acción) pide confirmar; Enter confirma.
  local deleted; deleted=$(count "comando eliminado id=mayus$"); loads=$(count "configuración cargada")
  if wait_key 3 && highlight mayus; then
    lk Meta+k; for _ in 1 2 3 4 5; do lk ArrowDown; done; lk Enter
    sleep 0.5                                # el diálogo de confirmar no sale en el log
    if [[ "$(count "comando eliminado id=mayus$")" == "$deleted" ]]; then
      lk Enter                                # confirmar
    fi
    if wait_count "comando eliminado id=mayus$" $((deleted + 1)) 5 && wait_count "configuración cargada" $((loads + 1)) 5 \
       && ! last_rows | grep -qx mayus && [[ "$(field mayus title)" == "sin comando" ]]; then
      row "Eliminar: fuera del launcher" "✅" "$(grep 'launcher filas=' "$LOG" | tail -1)"
    else
      row "Eliminar: fuera del launcher" "❌" "$(grep -E 'comando (eliminado|sin eliminar)|launcher filas=' "$LOG" | tail -2 | tr '\n' ' ')"
    fi
  else
    row "Eliminar: fuera del launcher" "❌" "el launcher no volvió con «mayus»; $(tail -1 "$LOG")"
  fi
  pick close; wait_hidden 2 || true
  osa 'tell application "TextEdit" to activate' >/dev/null; wait_front com.apple.TextEdit 5 || true; select_all
  ready=$(count "resultado listo"); reports=$(count "^zapdos: app="); ignored=$(count "atajo ignorado")
  key 32 "control down, option down"          # ⌃⌥U, ya sin comando
  sleep 3                                     # negativa: que no arranque nada
  if [[ "$(count "resultado listo")" == "$ready" && "$(count "^zapdos: app=")" == "$reports" \
        && "$(count "atajo ignorado")" == "$ignored" ]]; then
    row "Eliminar: su atajo no hace nada" "✅" "sin Invocación tras ⌃⌥U"
  else
    row "Eliminar: su atajo no hace nada" "❌" "listo ${ready}→$(count "resultado listo"), informes ${reports}→$(count "^zapdos: app="), ignorados ${ignored}→$(count "atajo ignorado")"
  fi
  close_doc
  loads=$(count "configuración cargada")
  cp "$OUT/commands.orig.toml" "$TOML"
  wait_count "configuración cargada" $((loads + 1)) 5 || true
}

# Borradores (ticket 02 de launcher-seams): Esc en el editor con cambios vuelve al launcher sin
# diálogo y deja la fila «Borrador» (y `drafts.json`); Esc sin cambios no deja nada; Enter sobre
# la fila reabre el editor con los cambios y guardar elimina la fila.
check_drafts() {
  say "Borrador: Esc con cambios, reabrirlo y guardarlo"
  cp "$TOML" "$OUT/commands.orig.toml"
  local z="$APP/Contents/MacOS/zapdos" drafts="$OUT/drafts.json"
  lk() { "$z" "--launcher-key=$1"; sleep 0.3; }
  ek() { "$z" "--editor-key=$1"; sleep 0.3; }
  last_rows() { grep 'launcher filas=' "$LOG" | tail -1 | sed 's/.*filas=//' | tr ',' '\n'; }
  highlight() { local i n; i=$(last_rows | grep -nx "$1" | cut -d: -f1); [[ -n "$i" ]] || return 1; for ((n = 1; n < i; n++)); do lk ArrowDown; done; }
  local opened editors rows saved
  pick close; wait_hidden 2 || true
  opened=$(count "launcher visible_ms"); editors=$(count "editor id=mayus")
  launcher
  if ! { wait_count "launcher visible_ms" $((opened + 1)) 5 && wait_key 3 && highlight mayus; }; then
    row "Borrador: Esc con cambios" "❌" "el launcher no apareció con «mayus»; $(tail -1 "$LOG")"
    return
  fi
  lk Meta+k; lk ArrowDown; lk ArrowDown; lk Enter   # ⌘K → Editar
  wait_count "editor id=mayus" $((editors + 1)) 5 || true
  rows=$(count "launcher filas=")
  ek Escape                                     # sin cambios: sin diálogo y sin Borrador
  if wait_count "launcher filas=" $((rows + 1)) 5 && ! last_rows | grep -q '^borrador:' && [[ ! -s "$drafts" || "$(cat "$drafts")" == "[]" ]]; then
    row "Borrador: Esc sin cambios no deja nada" "✅" "$(grep 'launcher filas=' "$LOG" | tail -1)"
  else
    row "Borrador: Esc sin cambios no deja nada" "❌" "$(grep 'launcher filas=' "$LOG" | tail -1)"
  fi
  wait_key 3 || true; highlight mayus || true
  lk Meta+k; lk ArrowDown; lk ArrowDown; lk Enter
  editors=$(count "editor id=mayus"); wait_count "editor id=mayus" $((editors + 1)) 5 || true
  "$z" '--editor-set={"title":"Mayúsculas a medias"}'; sleep 0.5
  rows=$(count "launcher filas=")
  ek Escape                                     # con cambios: vuelve al launcher con el Borrador
  if wait_count "launcher filas=" $((rows + 1)) 5 && [[ "$(last_rows | head -1)" == "borrador:mayus" ]] \
     && grep -q "Mayúsculas a medias" "$drafts" 2>/dev/null; then
    row "Borrador: Esc con cambios deja la fila" "✅" "$(grep 'launcher filas=' "$LOG" | tail -1)"
  else
    row "Borrador: Esc con cambios deja la fila" "❌" "$(grep 'launcher filas=' "$LOG" | tail -1); $(cat "$drafts" 2>/dev/null | head -c 200)"
    return
  fi
  # Enter sobre la fila (la primera, resaltada) lo reabre con los cambios; ⌘Enter guarda.
  editors=$(count "editor id=mayus"); saved=$(count "comando guardado id=mayus$"); rows=$(count "launcher filas=")
  wait_key 3 || true
  lk Enter
  wait_count "editor id=mayus" $((editors + 1)) 5 || true
  ek Meta+Enter
  if wait_count "comando guardado id=mayus$" $((saved + 1)) 5 && wait_count "launcher filas=" $((rows + 1)) 5 \
     && ! last_rows | grep -q '^borrador:' && ! grep -q "Mayúsculas a medias" "$drafts" 2>/dev/null \
     && grep -q 'title = "Mayúsculas a medias"' "$TOML"; then
    row "Borrador: abrirlo y guardar lo elimina" "✅" "$(grep 'launcher filas=' "$LOG" | tail -1)"
  else
    row "Borrador: abrirlo y guardar lo elimina" "❌" "$(grep -E 'comando (guardado|sin guardar)|launcher filas=' "$LOG" | tail -2 | tr '\n' ' ')"
  fi
  # Atajo del launcher con cambios (launcher-seams 03): con el editor visible el atajo cierra la
  # ventana; el siguiente abre la búsqueda y el editor queda como Borrador.
  pick close; wait_hidden 2 || true
  opened=$(count "launcher visible_ms"); editors=$(count "editor id=mayus")
  launcher
  if wait_count "launcher visible_ms" $((opened + 1)) 5 && wait_key 3 && highlight mayus; then
    lk Meta+k; lk ArrowDown; lk ArrowDown; lk Enter
    wait_count "editor id=mayus" $((editors + 1)) 5 || true
    "$z" '--editor-set={"title":"Mayúsculas por atajo"}'; sleep 0.5
    launcher; wait_hidden 2 || true             # con la ventana visible, el atajo la cierra
    rows=$(count "launcher filas="); opened=$(count "launcher visible_ms")
    launcher                                    # el editor queda como Borrador y abre la búsqueda
    if wait_count "launcher filas=" $((rows + 1)) 5 && [[ "$(last_rows | head -1)" == "borrador:mayus" ]] \
       && grep -q "Mayúsculas por atajo" "$drafts" 2>/dev/null; then
      row "Borrador: salir por el atajo del launcher" "✅" "$(grep 'launcher filas=' "$LOG" | tail -1)"
    else
      row "Borrador: salir por el atajo del launcher" "❌" "$(grep 'launcher filas=' "$LOG" | tail -1); $(head -c 200 "$drafts" 2>/dev/null)"
    fi
    editors=$(count "editor id=mayus"); saved=$(count "comando guardado id=mayus$")
    wait_key 3 || true
    lk Enter                                    # lo reabre y ⌘Enter lo guarda: no queda el Borrador
    wait_count "editor id=mayus" $((editors + 1)) 5 || true
    ek Meta+Enter
    wait_count "comando guardado id=mayus$" $((saved + 1)) 5 || true
  else
    row "Borrador: salir por el atajo del launcher" "❌" "el launcher no apareció con «mayus»; $(tail -1 "$LOG")"
  fi
  pick close; wait_hidden 2 || true
  loads=$(count "configuración cargada")
  cp "$OUT/commands.orig.toml" "$TOML"
  wait_count "configuración cargada" $((loads + 1)) 5 || true
}

if want editor; then check_editor; check_duplicate_delete; check_drafts; fi
if want recarga; then check_reload; fi
grep -q "sk-ant" "$LOG" && row "Keys en el log" "❌" "revisa $LOG" || true

say "Resumen en $REPORT"
cat "$REPORT"
! grep -q '❌' "$REPORT"
