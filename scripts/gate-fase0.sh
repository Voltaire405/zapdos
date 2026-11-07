#!/usr/bin/env bash
# Gate de la Fase 0 (ticket 05): ejecuta la matriz del spike en macOS de forma
# automática con osascript y resume estrategia, latencias p95 y fidelidad del
# clipboard. Las apps que no se pueden conducir por script (Slack, Terminal)
# se prueban con una confirmación guiada.
#
# Uso: ./scripts/gate-fase0.sh [textedit|chrome|vscode|slack|terminal|clipboard]...
#      (sin argumentos ejecuta todo)
set -euo pipefail

cd "$(dirname "$0")/.."
OUT=target/gate
LOG="$PWD/$OUT/spike.log"  # absoluta: launchd resuelve rutas relativas desde /
REPORT="$OUT/resultado.md"
BIN="$PWD/target/debug/zapdos-spike"
LABEL=dev.zapdos.spike
RUNS="${RUNS:-20}"
mkdir -p "$OUT"

say()  { printf '\n\033[1;34m▸ %s\033[0m\n' "$1"; }
row()  { printf '| %s | %s | %s |\n' "$1" "$2" "$3" >> "$REPORT"; printf '  %-28s %-10s %s\n' "$1" "$2" "$3"; }
osa()  { osascript -e "$1"; }
jxa()  { osascript -l JavaScript -e "$1"; }
# ⌃⌥U (key code 32 = U), el atajo del spike.
hotkey() { osa 'tell application "System Events" to key code 32 using {control down, option down}'; }
select_all() { osa 'tell application "System Events" to keystroke "a" using command down'; }
# Lee el texto de la app enfocada con ⌘A ⌘C (usa el clipboard: solo fuera de la prueba de clipboard).
read_focused() { select_all; sleep 0.2; osa 'tell application "System Events" to keystroke "c" using command down'; sleep 0.3; pbpaste; }
log_lines() { grep -c '^zapdos-spike: app=' "$LOG" 2>/dev/null || true; }
last_report() { grep '^zapdos-spike: app=' "$LOG" | tail -1 | sed 's/^zapdos-spike: //'; }

start_spike() {
  say "Compilando, firmando y arrancando el spike con launchd"
  cargo build -q
  codesign --force --sign "Zapdos Dev" "$BIN" 2>/dev/null
  stop_spike
  : > "$LOG"
  launchctl submit -l "$LABEL" -o "$LOG" -e "$LOG" -- "$BIN"
  local i
  for ((i = 0; i < 50; i++)); do grep -q "residente" "$LOG" 2>/dev/null && break; sleep 0.1; done
  grep -q "permiso de Accesibilidad concedido" "$LOG" \
    || { echo "El spike no arrancó con permiso de Accesibilidad. Log:"; cat "$LOG"; exit 1; }
}
# Quita el job y espera a que launchd lo dé de baja (remove es asíncrono).
# Copia las keys reales del llavero a archivos 0600 en `dir` para la app de depuración
# (ZAPDOS_TEST_KEYS_DIR): cada compilación cambia el cdhash y el llavero volvería a pedir la
# contraseña. `security` ya está autorizado en el ítem, así que no abre diálogos.
make_test_keys() { # dir
  local dir="${1:?}" id
  (umask 077; mkdir -p "$dir")
  for id in anthropic openai; do
    (umask 077; security find-generic-password -s zapdos -a "$id" -w > "$dir/$id" 2>/dev/null) || rm -f "$dir/$id"
  done
}
forget_test_keys() { rm -f "${1:?}/anthropic" "${1:?}/openai"; rmdir "${1:?}" 2>/dev/null || true; }
stop_spike() {
  launchctl remove "$LABEL" 2>/dev/null || true
  local i; for ((i = 0; i < 50; i++)); do launchctl list "$LABEL" >/dev/null 2>&1 || return 0; sleep 0.1; done
}

# Comprueba una ejecución: compara el texto final con el esperado y anota el reporte del log.
check() { # nombre, texto_final, esperado, lineas_antes
  local name="$1" got="$2" want="$3" before="$4" rep="-"
  [[ "$(log_lines)" -gt "$before" ]] && rep=$(last_report)
  if [[ "$got" == "$want" ]]; then row "$name" "✅" "$rep"; else row "$name" "❌ («${got}»)" "$rep"; fi
}

# ── TextEdit: AX, lectura directa del documento ─────────────────────────────
run_textedit() { # n
  local n="$1" i before got fails=0
  open -a TextEdit; until pgrep -xq TextEdit; do sleep 0.2; done; sleep 1
  for ((i = 1; i <= n; i++)); do
    osascript -e 'tell application "TextEdit" to activate' \
      -e 'tell application "TextEdit" to make new document with properties {text:"hola zapdos"}' >/dev/null
    sleep 0.4; select_all; sleep 0.2
    before=$(log_lines); hotkey; sleep 1
    got=$(osa 'tell application "TextEdit" to get text of front document')
    osa 'tell application "TextEdit" to close front document saving no'
    if [[ "$n" -eq 1 ]]; then check "TextEdit" "$got" "HOLA ZAPDOS" "$before"
    elif [[ "$got" != "HOLA ZAPDOS" ]]; then fails=$((fails + 1)); fi
  done
  [[ "$n" -gt 1 ]] && row "TextEdit × $n" "$([[ $fails -eq 0 ]] && echo ✅ || echo "❌ $fails fallos")" "reemplazos correctos: $((n - fails))/$n"
  return 0
}

# ── Chrome: textarea y contenteditable desde un HTML local ──────────────────
run_chrome() {
  local kind html before got
  for kind in textarea contenteditable; do
    html="$PWD/$OUT/$kind.html"
    if [[ $kind == textarea ]]; then
      printf '<textarea id=e autofocus>hola zapdos</textarea>' > "$html"
    else
      printf '<div id=e contenteditable>hola zapdos</div><script>e.focus()</script>' > "$html"
    fi
    open -a "Google Chrome" "file://$html"; sleep 2
    select_all; sleep 0.2
    before=$(log_lines); hotkey; sleep 1.2
    got=$(read_focused)
    check "Chrome ($kind)" "$got" "HOLA ZAPDOS" "$before"
    osa 'tell application "System Events" to keystroke "w" using command down'
  done
}

# ── VS Code: archivo temporal, se guarda y se lee del disco ─────────────────
run_vscode() {
  local f="$PWD/$OUT/vscode.txt" before got
  printf 'hola zapdos' > "$f"
  open -a "Visual Studio Code" "$f"; sleep 4
  osa 'tell application "Visual Studio Code" to activate'; sleep 1
  select_all; sleep 0.2
  before=$(log_lines); hotkey; sleep 1.2
  osa 'tell application "System Events" to keystroke "s" using command down'; sleep 0.5
  got=$(cat "$f")
  check "VS Code" "$got" "HOLA ZAPDOS" "$before"
  osa 'tell application "System Events" to keystroke "w" using command down'
}

# ── Guiado: apps que no se pueden conducir con seguridad por script ─────────
guided() { # nombre, instrucción
  local name="$1" before ans
  say "$name (guiado)"
  printf '  %s\n  Pulsa ⌃⌥U tú mismo y vuelve aquí.\n' "$2"
  before=$(log_lines)
  until [[ "$(log_lines)" -gt "$before" ]]; do sleep 0.5; done
  printf '  Log: %s\n' "$(last_report)"
  read -r -p "  ¿Se leyó y reemplazó correctamente? [s/N/d=documentar] " ans
  case "$ans" in
    [sS]*) row "$name" "✅" "$(last_report)" ;;
    [dD]*) read -r -p "  Describe el comportamiento: " ans; row "$name" "📝 $ans" "$(last_report)" ;;
    *)     row "$name" "❌" "$(last_report)" ;;
  esac
}

# ── Clipboard: RTF + PNG + tipo propio, idéntico tras N ejecuciones ─────────
clip_set() {
  local png="$PWD/$OUT/img.png"
  sips -s format png /System/Library/CoreServices/CoreTypes.bundle/Contents/Resources/GenericDocumentIcon.icns \
    --out "$png" >/dev/null
  jxa "ObjC.import('AppKit');
    var pb = \$.NSPasteboard.generalPasteboard; pb.clearContents;
    var it = \$.NSPasteboardItem.alloc.init;
    it.setStringForType(\$('{\\\\rtf1\\\\ansi {\\\\b negrita} zapdos}'), \$('public.rtf'));
    it.setStringForType(\$('texto plano zapdos'), \$('public.utf8-plain-text'));
    it.setDataForType(\$.NSData.dataWithContentsOfFile(\$('$png')), \$('public.png'));
    it.setStringForType(\$('propio'), \$('dev.zapdos.custom'));
    pb.writeObjects(\$([it]));" >/dev/null
}
# Huella del clipboard: una línea por ítem y tipo con el sha256 de sus datos,
# o «nil» si el tipo se anuncia pero no tiene datos (macOS lo deriva al pedirlo).
clip_fingerprint() {
  jxa "ObjC.import('AppKit');
    var items = \$.NSPasteboard.generalPasteboard.pasteboardItems, out = [];
    for (var i = 0; i < items.count; i++) { var it = items.objectAtIndex(i), ts = it.types;
      for (var j = 0; j < ts.count; j++) { var t = ts.objectAtIndex(j), d = it.dataForType(t);
        out.push(i + ' ' + t.js + ' ' + (d.isNil() ? 'NIL' : d.base64EncodedStringWithOptions(0).js)); } }
    out.join('\n');" | while read -r i t b64; do
      if [[ "$b64" == NIL ]]; then printf '%s %s nil\n' "$i" "$t"
      else printf '%s %s %s\n' "$i" "$t" "$(printf '%s' "$b64" | shasum -a 256 | cut -c1-16)"; fi
    done
}
run_clipboard() {
  say "Clipboard: $RUNS ejecuciones seguidas en TextEdit con RTF, imagen y tipo propio"
  clip_set; clip_fingerprint > "$OUT/clip-antes.txt"
  run_textedit "$RUNS"
  sleep 1; clip_fingerprint > "$OUT/clip-despues.txt"
  # Cuentan los tipos con datos antes de la prueba: deben seguir idénticos.
  # Los tipos derivados por macOS (nil antes) se informan aparte, sin fallar.
  local lost derived
  lost=$(grep -v ' nil$' "$OUT/clip-antes.txt" | grep -vxF -f "$OUT/clip-despues.txt" || true)
  derived=$(awk '$3 == "nil" { print $2 }' "$OUT/clip-antes.txt" | tr '\n' ' ')
  if [[ -z "$lost" ]]; then
    row "Clipboard tras $RUNS ejecuciones" "✅" "$(grep -vc ' nil$' "$OUT/clip-antes.txt") tipos con datos idénticos${derived:+; derivados por macOS: $derived}"
  else
    row "Clipboard tras $RUNS ejecuciones" "❌" "cambiaron: $(printf '%s' "$lost" | awk '{ print $2 }' | tr '\n' ' ')"
  fi
}

# p95 de captura por estrategia (objetivo: ax < 150 ms, copia_simulada < 400 ms).
latencies() {
  say "Latencias de captura (p95)"
  grep -o 'estrategia=[a-z_]* captura_ms=[0-9.]*' "$LOG" | sed 's/estrategia=//; s/captura_ms=//' \
    | sort -k1,1 -k2,2n | awk '
      { v[$1, ++n[$1]] = $2 }
      END { for (s in n) { k = int(0.95 * n[s] + 0.999); if (k < 1) k = 1
              lim = (s == "ax") ? 150 : (s == "copia_simulada") ? 400 : 0
              ok = (lim && v[s, k] < lim) ? "✅" : (lim ? "❌" : "-")
              printf "%s\t%s\t%d muestras, p95=%.1f ms (objetivo < %d ms)\n", s, ok, n[s], v[s, k], lim } }' \
    | while IFS=$'\t' read -r s ok detail; do row "Latencia $s" "$ok" "$detail"; done
  # Una espera agotada indica un modificador «pegado» (p. ej. ⌘ sin liberar tras un evento simulado).
  local stuck total
  stuck=$(grep -c 'modificadores_sueltos=false' "$LOG" || true)
  total=$(grep -c 'modificadores_sueltos=' "$LOG" || true)
  row "Modificadores liberados" "$([[ $stuck -eq 0 ]] && echo ✅ || echo ❌)" "$((total - stuck))/$total esperas sin agotar el timeout"
}

[[ "${1:-}" == --source ]] && return 0
CASES=("$@"); [[ ${#CASES[@]} -eq 0 ]] && CASES=(textedit chrome vscode slack terminal clipboard)
printf '# Gate Fase 0 — %s\n\n| Prueba | Resultado | Detalle |\n|---|---|---|\n' "$(date '+%F %T')" > "$REPORT"
trap stop_spike EXIT
start_spike
for c in "${CASES[@]}"; do
  case "$c" in
    textedit)  say "TextEdit"; run_textedit 1 ;;
    chrome)    say "Chrome";   run_chrome ;;
    vscode)    say "VS Code";  run_vscode ;;
    slack)     guided "Slack" "Escribe texto en el cuadro de mensaje de Slack (SIN enviarlo) y selecciónalo." ;;
    terminal)  guided "Terminal (solo lectura)" "Selecciona texto en una ventana de Terminal. Anota qué pasa al pegar (d)." ;;
    clipboard) run_clipboard ;;
    *) echo "Caso desconocido: $c"; exit 2 ;;
  esac
done
latencies
row "Pages / Word" "⏭️" "no instalados en este Mac"
say "Resumen en $REPORT"
