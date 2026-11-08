#!/usr/bin/env bash
# E2E del icono de estado (ticket 12), sin teclado ni red: compila Zapdos.app en debug, la
# lanza con un commands.toml de prueba y pulsa ítems del menú con `zapdos --icono=<id>` (solo
# en depuración; la segunda instancia lo reenvía a la primera). Cada cambio del icono deja en
# el log una línea `icono estado=… visible=… tooltip=«…» menu=…` que es lo que se comprueba.
#
# Ajustes (tickets 13 y 04): `zapdos --settings=<orden>` guarda keys FALSAS (account e2e-fake
# por ZAPDOS_KEY_ACCOUNT, se borra al salir) que se comprueban contra un servidor local
# (ZAPDOS_ANTHROPIC_URL), cambia el modelo predeterminado y simula revocar el permiso. La key
# real nunca se lee ni se pisa y nunca se llama a la API real.
#
# Uso: ./scripts/e2e-icono.sh        (SKIP_BUILD=1 reutiliza el .app ya compilado)
set -euo pipefail

cd "$(dirname "$0")/.."
PREFIX=zapdos
source scripts/lib.sh

APP="$PWD/target/debug/bundle/macos/Zapdos.app"
OUT=target/e2e-icono; mkdir -p "$OUT"
LOG="$PWD/$OUT/app.log"
REPORT="$OUT/resultado.md"
TOML="$PWD/$OUT/commands.toml"
# Atajos del sistema simulados (com.apple.symbolichotkeys en JSON; solo en depuración).
SYM="$PWD/$OUT/symbolichotkeys.json"
system_hotkeys() { # spotlight(0|1) fuente_de_entrada(true|false)
  printf '{"AppleSymbolicHotKeys": {"60": {"enabled": false}, "61": {"enabled": %s}, "64": {"enabled": %s}, "65": {"enabled": false}}}' "$2" "$1" > "$SYM"
}
system_hotkeys 0 false

# La API de Anthropic simulada en local: primero un servidor que acepta y no responde (el
# stream queda en vuelo hasta cerrarlo) y después el servidor falso de Ajustes.
FAKE_PORT=8798
# Permiso de Accesibilidad simulado (solo depuración): «1» concedido, «0» revocado.
AX="$PWD/$OUT/ax"; echo 1 > "$AX"
KEYS="$PWD/$OUT/keys"
FAKE_ACCOUNT=e2e-fake
launch() { open --env "ZAPDOS_CONFIG=$TOML" --env "ZAPDOS_TEST_KEYS_DIR=$KEYS" --env "ZAPDOS_KEY_ACCOUNT=$FAKE_ACCOUNT" --env "ZAPDOS_ANTHROPIC_URL=http://127.0.0.1:$FAKE_PORT/v1" --env "ZAPDOS_AX_FILE=$AX" --env "ZAPDOS_SYMBOLIC_HOTKEYS=$SYM" --stdout "$LOG" --stderr "$LOG" "$APP"; }
valid() { # visible
  cat > "$TOML" <<EOF
[launcher]
hotkey = "Alt+Space"

[tray]
visible = $1

[[command]]
id = "mayus"
title = "Mayúsculas"
hotkey = "Ctrl+Alt+U"
prompt = "{clipboard}"
EOF
}
broken() { printf '[launcher]\nhotkey = "Alt+Space"\nvisible = sí\n' > "$TOML"; }   # línea 3

last_icono() { grep '^zapdos: icono ' "$LOG" | tail -1; }
click() { "$APP/Contents/MacOS/zapdos" "--icono=$1" >/dev/null 2>&1 || true; }
# Pulsa un ítem y espera la siguiente línea del icono que contenga el patrón.
expect() { # nombre, ítem, patrón
  local before; before=$(count '^zapdos: icono ')
  click "$2"
  local i line=""
  for ((i = 0; i < 50; i++)); do
    line=$(grep '^zapdos: icono ' "$LOG" | tail -n +"$((before + 1))" | grep -F -- "$3" | tail -1 || true)
    [[ -n "$line" ]] && break; sleep 0.1
  done
  row "$1" "$([[ -n "$line" ]] && echo ✅ || echo ❌)" "${line:-$(last_icono)}"
}

if [[ -z "${SKIP_BUILD:-}" ]]; then
  say "Compilando Zapdos.app (debug)"
  [[ -d app/ui/node_modules ]] || pnpm --dir app/ui install --frozen-lockfile
  (cd app && ui/node_modules/.bin/tauri build --debug --bundles app) >"$OUT/build.log" 2>&1 \
    || { tail -30 "$OUT/build.log"; exit 1; }
  codesign --force --deep --sign "Zapdos Dev" "$APP" 2>/dev/null || true
fi

printf '# E2E icono de estado — %s\n\n| Prueba | Resultado | Detalle |\n|---|---|---|\n' "$(date '+%F %T')" > "$REPORT"

say "Iconos de estado"
for s in idle running paused attention; do
  w1=$(sips -g pixelWidth app/src-tauri/icons/tray/$s.png | awk '/pixelWidth/{print $2}')
  w2=$(sips -g pixelWidth "app/src-tauri/icons/tray/$s@2x.png" | awk '/pixelWidth/{print $2}')
  row "Icono $s" "$([[ $w1 == 18 && $w2 == 36 ]] && echo ✅ || echo ❌)" "${w1}px / ${w2}px"
done
n=$(shasum app/src-tauri/icons/tray/*@2x.png | awk '{print $1}' | sort -u | wc -l | tr -d ' ')
row "Un dibujo por estado" "$([[ $n == 4 ]] && echo ✅ || echo ❌)" "$n dibujos distintos"

say "Arranque"
stop_spike; stop_app; : > "$LOG"
forget_key() { security delete-generic-password -s zapdos -a "$FAKE_ACCOUNT" >/dev/null 2>&1 || true; }
cleanup() { stop_app; rm -rf "$KEYS"; forget_key; [[ -n "${fake:-}" ]] && kill "$fake" 2>/dev/null; rm -f "$OUT/settings.json"; }
forget_key; rm -f "$OUT/settings.json"; rm -rf "$KEYS"; (umask 077; mkdir -p "$KEYS")
trap cleanup EXIT
valid true
t0=$(perl -MTime::HiRes=time -e 'printf "%d", time*1000')
launch
for ((i = 0; i < 100; i++)); do grep -q 'estado=idle visible=true' "$LOG" 2>/dev/null && break; sleep 0.05; done
ms=$(( $(perl -MTime::HiRes=time -e 'printf "%d", time*1000') - t0 ))
row "Icono al arrancar" "$( ((ms <= 1000)) && echo ✅ || echo ⚠️)" "${ms} ms desde open (incluye lanzar el proceso)"
# El icono sale antes de cargar commands.toml (hilo del watcher): se espera al atajo real.
wait_until 10 grep -q 'abre el launcher' "$LOG" || true
line=$(last_icono)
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
# Key FALSA de prueba para la Invocación; se quita antes de Ajustes.
(umask 077; echo "sk-ant-e2e-stall" > "$KEYS/$FAKE_ACCOUNT")
nc -l "$FAKE_PORT" >/dev/null 2>&1 & stall=$!
# Sin conectar: el servidor acepta una sola conexión.
listening() { lsof -nP -iTCP:"$FAKE_PORT" -sTCP:LISTEN >/dev/null 2>&1; }
wait_until 2 listening || true
expect "Running" recent:mayus 'Cancelar: Mayúsculas'
click cancel
kill "$stall" 2>/dev/null || true; wait "$stall" 2>/dev/null || true
rm -f "$KEYS/$FAKE_ACCOUNT"
printf '%s' "$clip_saved" | pbcopy
for ((i = 0; i < 100; i++)); do [[ "$(last_icono)" == *estado=idle* ]] && break; sleep 0.1; done
line=$(last_icono)
[[ "$line" == *estado=idle* && "$line" == *"| Mayúsculas |"* ]] && row "Reciente en el menú" "✅" "$line" || row "Reciente en el menú" "❌" "$line"

say "Iniciar con la sesión (se activa y se vuelve a desactivar)"
ls ~/Library/LaunchAgents > "$OUT/agents-antes.txt" 2>/dev/null || true
expect "Autostart activado" autostart '[x] Iniciar con la sesión'
agent=$(ls ~/Library/LaunchAgents 2>/dev/null | grep -vxF -f "$OUT/agents-antes.txt" || true)
expect "Autostart desactivado" autostart '[ ] Iniciar con la sesión'
row "LaunchAgent" "$([[ -n "$agent" && ! -e ~/Library/LaunchAgents/$agent ]] && echo ✅ || echo ❌)" "creado y borrado: ${agent:-ninguno}"

say "Ajustes: keys, tiempos y permiso"
settings() { "$APP/Contents/MacOS/zapdos" "--settings=$1" >/dev/null 2>&1 || true; }
# Espera una línea nueva del log que contenga el patrón (desde la línea $1).
wait_log() { # desde, patrón, décimas
  local i line=""
  for ((i = 0; i < ${3:-50}; i++)); do
    line=$(tail -n +"$(($1 + 1))" "$LOG" | grep -F -- "$2" | tail -1 || true)
    [[ -n "$line" ]] && break; sleep 0.1
  done
  printf '%s' "$line"
}
lines() { wc -l < "$LOG" | tr -d ' '; }
# Servidor falso de GET /v1/models: 401 si la key lleva «BAD», 200 si no; tarda 2 s si lleva
# «SLOW». Apunta la x-api-key recibida.
cat > "$OUT/fake.py" <<'PY'
import http.server, sys, time
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        key = self.headers.get("x-api-key", "")
        open(sys.argv[2], "w").write(key)
        if "SLOW" in key:
            time.sleep(2)
        try:
            self.send_response(401 if "BAD" in key else 200); self.end_headers(); self.wfile.write(b'{"error":"' + key.encode() + b'"}')
        except OSError:
            pass
    def log_message(self, *a): pass
http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), H).serve_forever()
PY
python3 "$OUT/fake.py" "$FAKE_PORT" "$OUT/received-key" & fake=$!
FAKE="sk-ant-e2e-FAKE-$RANDOM$RANDOM"
in_keychain() { security find-generic-password -s zapdos -a "$FAKE_ACCOUNT" >/dev/null 2>&1 && echo sí || echo no; }
# Guarda `key` como el botón Guardar y espera su línea `guardar key …`.
save() { # key
  local n; n=$(lines); settings "save_key:$1"
  wait_log "$n" "guardar key $FAKE_ACCOUNT:" 100
}

n=$(lines); click settings
line=$(wait_log "$n" 'ajustes payload=' 100)
[[ "$line" == *'"account":"e2e-fake","has_key":false'* ]] && row "Ajustes… desde el menú" "✅" "sin key: has_key=false" || row "Ajustes… desde el menú" "❌" "${line:-sin payload}"
# Una key guardada con `security` (como las reales): saber que existe no debe abrir el
# diálogo del llavero ni bloquear Ajustes. Se borra antes de que la app guarde la suya.
security add-generic-password -U -s zapdos -a "$FAKE_ACCOUNT" -w "FAKE-sec-$RANDOM" >/dev/null
n=$(lines); settings open:ia
line=$(wait_log "$n" 'ajustes payload=' 50)
[[ "$line" == *'"account":"e2e-fake","has_key":true'* ]] && row "Key de \`security\` sin diálogo" "✅" "has_key=true" || row "Key de \`security\` sin diálogo" "❌" "${line:-sin payload}"
forget_key
line=$(save "$FAKE-BAD")
[[ "$line" == *"Key inválida (401)"* && "$(cat "$OUT/received-key" 2>/dev/null)" == "$FAKE-BAD" && $(in_keychain) == no ]] \
  && row "Key inválida: no se guarda" "✅" "${line#zapdos: }" || row "Key inválida: no se guarda" "❌" "${line:-sin respuesta}; llavero: $(in_keychain)"
line=$(save "$FAKE")
[[ "$line" == *"Key válida"* && $(in_keychain) == sí ]] \
  && row "Key válida: al llavero" "✅" "service zapdos, account $FAKE_ACCOUNT" || row "Key válida: al llavero" "❌" "${line:-sin respuesta}; llavero: $(in_keychain)"
n=$(lines); settings open:ia
line=$(wait_log "$n" 'ajustes payload=' 50)
[[ "$line" == *'"has_key":true'* ]] && row "El WebView sabe que hay key" "✅" "has_key=true" || row "El WebView sabe que hay key" "❌" "${line:-sin payload}"
settings "timings:300:10:1"; t0=$(perl -MTime::HiRes=time -e 'printf "%d", time*1000')
line=$(save "$FAKE-SLOW")
ms=$(( $(perl -MTime::HiRes=time -e 'printf "%d", time*1000') - t0 ))
[[ "$line" == *"No se pudo comprobar (tiempo agotado)"* ]] && row "Timeout editado sin reiniciar" "✅" "idle 1 s → sin comprobar en ${ms} ms" || row "Timeout editado sin reiniciar" "❌" "${line:-sin respuesta}"
settings "timings:300:10:60"
kill "$fake" 2>/dev/null; wait "$fake" 2>/dev/null || true; fake=""
line=$(save "$FAKE-OFF")
[[ "$line" == *"No se pudo comprobar (sin red)"* && $(in_keychain) == sí ]] \
  && row "Sin red: se guarda igual" "✅" "${line#zapdos: }" || row "Sin red: se guarda igual" "❌" "${line:-sin respuesta}; llavero: $(in_keychain)"
n=$(lines); settings delete_key
line=$(wait_log "$n" "key borrada de $FAKE_ACCOUNT")
pay=""; [[ -n "$line" ]] && { n=$(lines); settings open:ia; pay=$(wait_log "$n" '"has_key":false' 50); }
[[ -n "$pay" && $(in_keychain) == no ]] && row "Borrar la key" "✅" "fuera del llavero; has_key=false" || row "Borrar la key" "❌" "${line:-sin respuesta}; llavero: $(in_keychain)"

say "Comando sin key: aviso y Enter abre Ajustes en IA"
printf 'hola' | pbcopy
settings close
osa 'tell application "Finder" to activate' >/dev/null; wait_front com.apple.finder 5 || true
n=$(lines); click recent:mayus
line=$(wait_log "$n" 'resultado=LlmFailed("Configura tu key de Anthropic")' 50)
key_line=$(wait_log "$n" 'ventana key=true' 30)
[[ -n "$line" && -n "$key_line" ]] && row "Sin key: aviso en la vista" "✅" "Configura tu key de Anthropic" || row "Sin key: aviso en la vista" "❌" "${line:-$(tail -2 "$LOG" | tr '\n' ' ')}"
n=$(lines); key 36
line=$(wait_log "$n" 'ajustes abiertos sección=ia' 50)
row "Enter abre Ajustes en IA" "$([[ -n "$line" ]] && echo ✅ || echo ❌)" "${line:-$(tail -1 "$LOG")}"
printf '%s' "$clip_saved" | pbcopy

say "IA: modelo predeterminado"
loads=$(count 'configuración cargada')
sed -i '' '1s/^/default_model = "claude-haiku-5-5"  # mío\n/' "$TOML"
click reload; wait_count 'configuración cargada' $((loads + 1)) 5 || true
before=$(cat "$TOML")
n=$(lines); settings default_model:claude-opus-5-5
line=$(wait_log "$n" 'modelo predeterminado claude-opus-5-5')
[[ -n "$line" && "$(cat "$TOML")" == "${before/claude-haiku-5-5/claude-opus-5-5}" ]] \
  && row "Modelo: solo cambia el valor" "✅" 'default_model = "claude-opus-5-5"  # mío' || row "Modelo: solo cambia el valor" "❌" "$(diff <(printf '%s' "$before") "$TOML" | tr '\n' ' ')"
n=$(lines); settings open:ia
pay=$(wait_log "$n" '"default_model":"claude-opus-5-5"' 50)
row "Ajustes muestra el modelo" "$([[ -n "$pay" ]] && echo ✅ || echo ❌)" "${pay:+default_model=claude-opus-5-5}"
sha=$(shasum "$TOML"); n=$(lines); settings default_model:gpt-4o-mini
line=$(wait_log "$n" 'no está en el registro')
[[ -n "$line" && "$(shasum "$TOML")" == "$sha" ]] && row "Modelo fuera del registro" "✅" "rechazado sin escribir" || row "Modelo fuera del registro" "❌" "${line:-sin error}"
leaks=$(cat "$LOG" ~/Library/Logs/com.voltaire405.zapdos/zapdos.log "$TOML" "$OUT/settings.json" 2>/dev/null | grep -c -F -- "$FAKE" || true)
row "La key nunca sale" "$( ((leaks == 0)) && echo ✅ || echo ❌)" "$leaks apariciones en payloads al WebView, logs y toml"

say "Ajustes desde el launcher: ⌘, y la fila «Ajustes»"
settings close
osa 'tell application "Finder" to activate' >/dev/null; wait_front com.apple.finder 5 || true
n=$(lines); click launcher; wait_log "$n" 'launcher visible_ms' 50 >/dev/null; wait_log "$n" 'ventana key=true' 30 >/dev/null
# Las teclas de System Events no llegan al campo del launcher: `--launcher-key` las entrega
# al mismo manejador.
lkey() { "$APP/Contents/MacOS/zapdos" "--launcher-key=$1" >/dev/null 2>&1 || true; }
n=$(lines); lkey "Meta+,"
line=$(wait_log "$n" 'ajustes abiertos' 50)
row "⌘, abre Ajustes" "$([[ -n "$line" ]] && echo ✅ || echo ❌)" "${line:-$(tail -1 "$LOG")}"
settings close
osa 'tell application "Finder" to activate' >/dev/null; wait_front com.apple.finder 5 || true
n=$(lines); click launcher; wait_log "$n" 'launcher visible_ms' 50 >/dev/null; wait_log "$n" 'ventana key=true' 30 >/dev/null
# Con la búsqueda vacía, «Ajustes» es la última fila: ↓ se para en ella aunque haya más
# filas fijas («Importar comandos»…).
# Las teclas del panel no salen en el log: una pausa corta entre ellas.
n=$(lines); for _ in 1 2 3 4 5 6; do lkey ArrowDown; sleep 0.1; done; sleep 0.1; lkey Enter
line=$(wait_log "$n" 'ajustes abiertos' 50)
row "Fila «Ajustes» abre Ajustes" "$([[ -n "$line" ]] && echo ✅ || echo ❌)" "${line:-$(tail -1 "$LOG")}"
settings close

n=$(lines); echo 0 > "$AX"; t0=$(perl -MTime::HiRes=time -e 'printf "%d", time*1000')
line=$(wait_log "$n" 'estado=attention visible=true tooltip=«Zapdos · Falta el permiso de Accesibilidad»' 60)
ms=$(( $(perl -MTime::HiRes=time -e 'printf "%d", time*1000') - t0 ))
[[ -n "$line" ]] && ((ms <= 5000)) && row "Permiso revocado → attention" "✅" "${ms} ms" || row "Permiso revocado → attention" "❌" "${line:-sin cambio} (${ms} ms)"
n=$(lines); echo 1 > "$AX"
line=$(wait_log "$n" 'estado=idle' 60)
row "Permiso concedido → idle" "$([[ -n "$line" ]] && echo ✅ || echo ❌)" "${line:-sigue en attention}"

pgrep -xq "System Settings" && was_open=1 || was_open=0
n=$(lines); settings open_accessibility
line=$(wait_log "$n" 'abriendo x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility')
for ((i = 0; i < 50; i++)); do pgrep -xq "System Settings" && break; sleep 0.1; done
pgrep -xq "System Settings" && opened=sí || opened=no
row "Onboarding: botón al panel" "$([[ -n "$line" && $opened == sí ]] && echo ✅ || echo ❌)" "Privacy_Accessibility; Ajustes del Sistema abierto: $opened"
((was_open)) || pkill -x "System Settings" 2>/dev/null || true

say "Ajustes → General: barra de menús e inicio con la sesión"
n=$(lines); settings visible:0
line=$(wait_log "$n" 'estado=idle visible=false' 50)
grep -q '^visible = false$' "$TOML" && [[ -n "$line" ]] \
  && row "General: ocultar el icono" "✅" "[tray] visible = false escrito y aplicado" || row "General: ocultar el icono" "❌" "${line:-$(last_icono)}; $(grep -n '^visible' "$TOML")"
n=$(lines); echo 0 > "$AX"
line=$(wait_log "$n" 'estado=attention visible=true' 60)
row "General: visible en attention" "$([[ -n "$line" ]] && echo ✅ || echo ❌)" "${line:-$(last_icono)}"
n=$(lines); echo 1 > "$AX"; wait_log "$n" 'estado=idle visible=false' 60 >/dev/null
n=$(lines); settings visible:1
line=$(wait_log "$n" 'estado=idle visible=true' 50)
grep -q '^visible = true$' "$TOML" && [[ -n "$line" ]] \
  && row "General: mostrar el icono" "✅" "[tray] visible = true" || row "General: mostrar el icono" "❌" "${line:-$(last_icono)}"
ls ~/Library/LaunchAgents > "$OUT/agents-antes.txt" 2>/dev/null || true
n=$(lines); settings autostart:1
line=$(wait_log "$n" '[x] Iniciar con la sesión' 50)
agent=$(ls ~/Library/LaunchAgents 2>/dev/null | grep -vxF -f "$OUT/agents-antes.txt" || true)
pay=$(wait_log "$n" '"autostart":true' 50)
[[ -n "$line" && -n "$agent" && -n "$pay" ]] && row "General: autostart → menú" "✅" "LaunchAgent $agent; menú y Ajustes marcados" \
  || row "General: autostart → menú" "❌" "${line:-menú sin marcar}; agente ${agent:-ninguno}; ${pay:-Ajustes sin refrescar}"
n=$(lines); click autostart
pay=$(wait_log "$n" '"autostart":false' 50)
[[ -n "$pay" && ! -e ~/Library/LaunchAgents/$agent ]] && row "Menú: autostart → Ajustes" "✅" "desmarcado en los dos; LaunchAgent borrado" \
  || row "Menú: autostart → Ajustes" "❌" "${pay:-Ajustes sin refrescar}"

say "Arranque sin permiso: onboarding"
stop_app; echo 0 > "$AX"; n=$(lines); launch
line=$(wait_log "$n" 'ajustes abiertos sección=permisos' 100)
pay=$(wait_log "$n" '"trusted":false' 50)
[[ -n "$line" && -n "$pay" ]] && row "Onboarding al arrancar" "✅" "Ajustes en Permisos, trusted=false" || row "Onboarding al arrancar" "❌" "${line:-no se abrió}"
echo 1 > "$AX"; wait_log "$n" 'permiso de Accesibilidad concedido' 60 >/dev/null

say "Grabador de atajos (zapdos --hotkey=<destino>:<atajo>)"
loads=$(count 'configuración cargada')
valid true
# Comentarios del usuario que la escritura debe conservar.
sed -i '' -e '1s/^/# mis atajos\n/' -e 's/^hotkey = "Ctrl+Alt+U"$/hotkey = "Ctrl+Alt+U"  # mío/' "$TOML"
click reload; wait_count 'configuración cargada' $((loads + 1)) 5 || true
# Guarda un atajo y espera su línea `atajo <destino> = <atajo>: <estado> …`.
hk() { # nombre, destino:atajo, estado esperado
  local before; before=$(count '^zapdos: atajo .* = ')
  "$APP/Contents/MacOS/zapdos" "--hotkey=$2" >/dev/null 2>&1 || true
  local i line=""
  for ((i = 0; i < 50; i++)); do
    line=$(grep '^zapdos: atajo .* = ' "$LOG" | tail -n +"$((before + 1))" | head -1 || true)
    [[ -n "$line" ]] && break; sleep 0.1
  done
  row "$1" "$([[ "$line" == *": $3 "* ]] && echo ✅ || echo ❌)" "${line:-sin respuesta}"
}
before=$(cat "$TOML")
osa 'tell application "Finder" to activate' >/dev/null; wait_front com.apple.finder 5 || true
# Control: antes del cambio, ⌥Space abre el launcher (y lo cierra).
n=$(lines); key 49 "option down"
line=$(wait_log "$n" 'launcher visible_ms' 30)
key 49 "option down"; wait_log "$n" 'ventana oculta' 30 >/dev/null
row "⌥Space abre el launcher" "$([[ -n "$line" ]] && echo ✅ || echo ❌)" "${line:-$(tail -1 "$LOG")}"
hk "Launcher → ⌃⌥J" launcher:Ctrl+Alt+J ok
expected=$(printf '%s' "$before" | sed 's/^hotkey = "Alt+Space"$/hotkey = "Ctrl+Alt+J"/')
[[ "$(cat "$TOML")" == "$expected" ]] && row "TOML: solo cambia el valor" "✅" "comentarios intactos" \
  || row "TOML: solo cambia el valor" "❌" "$(diff <(printf '%s' "$expected") "$TOML" | tr '\n' ' ')"
sleep 2.5   # el watcher sondea cada segundo: no debe registrar otra vez
n=$(count 'atajo Ctrl+Alt+J → launcher')
row "Registrado una vez" "$([[ $n == 1 ]] && echo ✅ || echo ❌)" "$n registros tras 2,5 s"
[[ "$(last_icono)" == *"⌃⌥J abre el launcher"* ]] && row "Tooltip al instante" "✅" "⌃⌥J" || row "Tooltip al instante" "❌" "$(last_icono)"
# El atajo nuevo abre el launcher (y lo cierra: toggle); el anterior ya no responde.
n=$(lines); key 38 "control down, option down"
line=$(wait_log "$n" 'launcher visible_ms' 30)
key 38 "control down, option down"; wait_log "$n" 'ventana oculta' 30 >/dev/null
row "⌃⌥J abre el launcher" "$([[ -n "$line" ]] && echo ✅ || echo ❌)" "${line:-$(tail -1 "$LOG")}"
n=$(lines); key 49 "option down"; sleep 1.5   # negativa: que no se abra
line=$(wait_log "$n" 'launcher visible_ms' 1)
row "⌥Space ya no responde" "$([[ -z "$line" ]] && echo ✅ || echo ❌)" "${line:-sin launcher en 1,5 s}"
sha=$(shasum "$TOML")
hk "Sin modificador" launcher:K rejected
hk "Reservado ⌘Q" launcher:Cmd+Q rejected
hk "Duplicado" launcher:Ctrl+Alt+U rejected
grep -q '«Mayúsculas»' "$LOG" && row "Motivo del duplicado" "✅" "ya lo usa «Mayúsculas»" || row "Motivo del duplicado" "❌" ""
system_hotkeys 1 true
regs=$(count 'atajo .* → launcher')
hk "En uso por el sistema" launcher:Ctrl+Alt+Space rejected
[[ "$(last_icono)" == *"estado=attention"*"Atajo ⌃⌥Space en uso por otra app"* ]] \
  && row "Conflicto → attention" "✅" "$(last_icono)" || row "Conflicto → attention" "❌" "$(last_icono)"
hk "⌘Space con Spotlight" launcher:Cmd+Space spotlight
[[ "$(shasum "$TOML")" == "$sha" ]] && row "Rechazos sin escribir" "✅" "sha igual" || row "Rechazos sin escribir" "❌" "commands.toml cambió"
[[ $(count 'atajo .* → launcher') == "$regs" ]] \
  && row "Sigue el anterior" "✅" "⌃⌥J, sin re-registrar" || row "Sigue el anterior" "❌" ""
system_hotkeys 0 true
hk "⌘Space sin Spotlight" launcher:Cmd+Space ok
grep -q 'atajo Cmd+Space → launcher' "$LOG" && [[ "$(last_icono)" == *estado=idle* ]] \
  && row "⌘Space registrado" "✅" "$(last_icono)" || row "⌘Space registrado" "❌" "$(last_icono)"
hk "Atajo de un comando" mayus:Ctrl+Alt+M ok
grep -q '^hotkey = "Ctrl+Alt+M"  # mío$' "$TOML" && grep -q 'atajo Ctrl+Alt+M → mayus' "$LOG" \
  && row "Comentario de línea" "✅" 'hotkey = "Ctrl+Alt+M"  # mío' || row "Comentario de línea" "❌" "$(grep -n Ctrl+Alt+M "$TOML")"

say "Arranque con el atajo del launcher en conflicto"
stop_app; : > "$LOG"
valid true; sed -i '' 's/^hotkey = "Alt+Space"$/hotkey = "Ctrl+Alt+Space"/' "$TOML"
system_hotkeys 0 true
launch
for ((i = 0; i < 100; i++)); do grep -q 'ajustes abiertos' "$LOG" 2>/dev/null && break; sleep 0.1; done
grep -q 'ajustes abiertos sección=atajos' "$LOG" && row "Ajustes con el grabador" "✅" "sección=atajos" || row "Ajustes con el grabador" "❌" "$(grep -m1 'en uso' "$LOG" || true)"
grep -q 'grabador on' "$LOG" && row "Enfocar no suelta atajos" "❌" "grabador on sin clic" || row "Enfocar no suelta atajos" "✅" "sin grabador on"
for ((i = 0; i < 30; i++)); do [[ "$(last_icono)" == *estado=attention* ]] && break; sleep 0.1; done
[[ "$(last_icono)" == *"Atajo ⌃⌥Space en uso por otra app"* ]] && row "Arranque → attention" "✅" "$(last_icono)" || row "Arranque → attention" "❌" "$(last_icono)"

say "Salir"
click quit
for ((i = 0; i < 70; i++)); do pgrep -xq zapdos || break; sleep 0.1; done
pgrep -xq zapdos && row "Salir" "❌" "sigue en marcha" || row "Salir" "✅" "proceso terminado"

grep -q 'no válido en el menú' "$LOG" && row "Atajos en el menú" "❌" "$(grep 'no válido en el menú' "$LOG" | head -1)" \
  || row "Atajos en el menú" "✅" "muda aceptó todos los aceleradores"

say "Resumen en $REPORT"
cat "$REPORT"
