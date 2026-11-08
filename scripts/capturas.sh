#!/usr/bin/env bash
# Capturas del tema (ticket 18) para revisión, sin teclas: el launcher sobre un fondo claro y
# otro oscuro, la vista de resultado (proveedor local falso), Ajustes y el icono de estado en
# sus cuatro estados. Salen en target/capturas/. Usa los hooks de depuración (`--icono=`,
# `--settings=`). Requiere permiso de Grabación de pantalla para la terminal, Pillow, y
# Accesibilidad (System Events) para situar el icono en la barra de menús.
#
# Uso: ./scripts/capturas.sh   # SKIP_BUILD=1 reutiliza el .app compilado
set -euo pipefail
cd "$(dirname "$0")/.."
PREFIX=zapdos
source scripts/lib.sh

APP="$PWD/target/debug/bundle/macos/Zapdos.app"
OUT=target/capturas; mkdir -p "$OUT"
LOG="$PWD/$OUT/app.log"
TOML="$PWD/$OUT/commands.toml"
PORT=18787
# Key FALSA para el servidor local (la real nunca se lee: account propia, sin llavero).
KEYS="$PWD/$OUT/keys"; (umask 077; mkdir -p "$KEYS"; echo "sk-ant-capturas" > "$KEYS/e2e-capturas")
z() { "$APP/Contents/MacOS/zapdos" "$@" >/dev/null 2>&1 || true; }

screencapture -x "$OUT/.permiso.png" 2>/dev/null \
  || { echo "Sin permiso de Grabación de pantalla para esta terminal (Ajustes del Sistema → Privacidad)."; exit 1; }
rm -f "$OUT/.permiso.png"

if [[ -z "${SKIP_BUILD:-}" ]]; then
  say "Compilando Zapdos.app (debug)"
  [[ -d app/ui/node_modules ]] || pnpm --dir app/ui install --frozen-lockfile
  (cd app && ui/node_modules/.bin/tauri build --debug --bundles app) >"$OUT/build.log" 2>&1 \
    || { tail -30 "$OUT/build.log"; exit 1; }
  codesign --force --deep --sign "Zapdos Dev" "$APP" 2>/dev/null || true
fi

valid() {
  cat > "$TOML" <<EOF
[launcher]
hotkey = "Alt+Space"

[[command]]
id = "resumir"
title = "Resumir"
hotkey = "Ctrl+Alt+R"
prompt = "Resume: {clipboard}"

# Uno por cada tipo de entrada, para que la captura muestre los badges de la lista.
[[command]]
id = "traducir"
title = "Traducir"
prompt = "Traduce al {argument name=\"idioma\"}: {selection}"

[[command]]
id = "corregir"
title = "Corregir"
prompt = "Corrige: {selection|clipboard}"

# El servidor falso no responde a los prompts con LENTO: el stream queda en vuelo.
[[command]]
id = "lento"
title = "Comando lento"
prompt = "LENTO {clipboard}"
EOF
}

# API de Anthropic falsa: responde siempre el mismo Markdown en streaming (Messages API),
# salvo a los prompts con LENTO, que deja sin respuesta.
python3 - "$PORT" <<'EOF' & fake=$!
import json, sys, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
TEXT = "## Resumen\n\nZapdos **transforma la selección** con un atajo:\n\n- Lee el texto\n- Llama al modelo\n- Pega el resultado\n"
class H(BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if b"LENTO" in body:
            time.sleep(60); return
        self.send_response(200); self.send_header("Content-Type", "text/event-stream"); self.end_headers()
        for w in TEXT.split(" "):
            delta = {"type": "content_block_delta", "delta": {"type": "text_delta", "text": w + " "}}
            self.wfile.write(b"data: " + json.dumps(delta).encode() + b"\n\n")
        self.wfile.write(b'data: {"type": "message_stop"}\n\n')
    def log_message(self, *a): pass
ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), H).serve_forever()
EOF
disown "$fake"
clip_saved=$(pbpaste 2>/dev/null || true)
cleanup() { stop_app; kill "$fake" 2>/dev/null || true; rm -rf "$KEYS"; printf '%s' "$clip_saved" | pbcopy; }
trap cleanup EXIT

say "Arrancando Zapdos"
stop_app; : > "$LOG"; valid
open --env "ZAPDOS_CONFIG=$TOML" --env "ZAPDOS_TEST_KEYS_DIR=$KEYS" --env "ZAPDOS_KEY_ACCOUNT=e2e-capturas" \
  --env "ZAPDOS_ANTHROPIC_URL=http://127.0.0.1:$PORT/v1" --stdout "$LOG" --stderr "$LOG" "$APP"
wait_until 15 grep -q "zapdos: residente" "$LOG" || { cat "$LOG"; exit 1; }
wait_until 10 grep -q "configuración cargada" "$LOG" || { cat "$LOG"; exit 1; }   # hilo del watcher

# Rectángulo «x,y,w,h» de la ventana de Zapdos de ese tamaño (CGWindowList, sin permisos).
bounds() { # ancho
  swift - "$1" <<'EOF'
import CoreGraphics
let l = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
for w in l where (w[kCGWindowOwnerName as String] as? String ?? "").lowercased() == "zapdos" {
  let b = w[kCGWindowBounds as String] as! [String: Double]
  if Int(b["Width"]!) == Int(CommandLine.arguments[1])! {
    print("\(Int(b["X"]!) - 24),\(Int(b["Y"]!) - 24),\(Int(b["Width"]!) + 48),\(Int(b["Height"]!) + 48)"); break
  }
}
EOF
}
shot() { # nombre, ancho de ventana
  local r; r=$(bounds "$2")
  [[ -n "$r" ]] && screencapture -x -R"$r" "$OUT/$1.png" && echo "  $OUT/$1.png" || echo "  ❌ $1: ventana no encontrada"
}

say "Launcher sobre fondo claro y oscuro"
for fondo in claro oscuro; do
  python3 -c "
import sys; from PIL import Image, ImageDraw
c = (245, 245, 240) if sys.argv[1] == 'claro' else (12, 12, 14)
im = Image.new('RGB', (1600, 1000), c); d = ImageDraw.Draw(im)
for i in range(0, 1600, 80): d.rectangle([i, 0, i + 40, 1000], fill=tuple(min(255, v + 40) if sys.argv[1] == 'oscuro' else v - 40 for v in c))
im.save(sys.argv[2])" "$fondo" "$OUT/fondo-$fondo.png"
  open -a Preview "$OUT/fondo-$fondo.png"; sleep 1.5
  osa 'tell application "Preview" to set bounds of front window to {0, 0, 1920, 1080}' >/dev/null 2>&1 || true
  sleep 0.5
  z --icono=launcher; sleep 1
  shot "launcher-${fondo}" 760
  z --icono=launcher; sleep 0.5
  osa 'tell application "Preview" to close front window' >/dev/null 2>&1 || true
done

say "Vista de resultado"
printf 'Un texto largo que resumir.' | pbcopy
z --icono=recent:resumir; sleep 2
shot resultado 760
z --icono=cancel; sleep 0.5

say "Ajustes"
z --settings=open; sleep 1.5
shot ajustes 600

say "Icono de estado"
item() { osa "tell application \"System Events\" to get {position, size} of menu bar item 1 of menu bar 2 of (first process whose unix id is $(pgrep -x zapdos))" | tr -d ' '; }
icon() { # nombre
  sleep 1
  local x y w h; IFS=, read -r x y w h <<<"$(item)"
  screencapture -x -R"$((x - 8)),0,$((w + 16)),$((h + 6))" "$OUT/icono-$1.png" && echo "  $OUT/icono-$1.png"
}
icon idle
sleep 0.3; z --icono=recent:lento; icon running; z --icono=cancel
z --icono=pause; icon paused; z --icono=pause
printf '[launcher]\nhotkey = "Alt+Space"\nvisible = sí\n' > "$TOML"; z --icono=reload; icon attention
valid; z --icono=reload
