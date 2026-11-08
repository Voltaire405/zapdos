# Helpers comunes de los scripts de prueba (gate-fase0, e2e-fase1, e2e-fase2, e2e-icono).
# Se carga con `source scripts/lib.sh` desde la raíz del repo. Cada script fija antes de
# usarlos `OUT`, `LOG` y `REPORT`, y `PREFIX` si prueba la app (`zapdos`) y no el spike.
# Ojo con bash 3.2: una variable seguida de un carácter no ASCII va entre llaves (`${got}»`).

# Prefijo de las líneas del binario bajo prueba en `$LOG`.
PREFIX="${PREFIX:-zapdos-spike}"
BIN="$PWD/target/debug/zapdos-spike"
LABEL=dev.zapdos.spike

say() { printf '\n\033[1;34m▸ %s\033[0m\n' "$1"; }
# Una fila del informe Markdown y de la consola. El detalle puede llevar `|` (el menú
# volcado): se escapa para no romper la tabla.
row() { printf '| %s | %s | %s |\n' "$1" "$2" "${3//|/\\|}" >> "$REPORT"; printf '  %-28s %-10s %s\n' "$1" "$2" "$3"; }
osa() { osascript -e "$1"; }
jxa() { osascript -l JavaScript -e "$1"; }
key() { # código, modificadores
  local m=""; [[ -n "${2:-}" ]] && m=" using {$2}"
  osa "tell application \"System Events\" to key code $1$m"
}
select_all() { osa 'tell application "System Events" to keystroke "a" using command down'; }
# ⌃⌥U (key code 32 = U), el atajo del spike.
hotkey() { key 32 "control down, option down"; }

# Líneas de `$LOG` que casan con el patrón.
count() { grep -c "$1" "$LOG" 2>/dev/null || true; }
# Repite la orden cada 0,1 s hasta que tenga éxito o pasen los segundos.
wait_until() { # segundos, orden…
  local secs="$1" i; shift
  for ((i = 0; i < secs * 10; i++)); do "$@" && return 0; sleep 0.1; done; return 1
}
log_lines() { count "^$PREFIX: app="; }
# Hay más informes de Invocación que `antes`.
more_reports() { [[ "$(log_lines)" -gt "$1" ]]; }
last_report() { grep "^$PREFIX: app=" "$LOG" | tail -1 | sed "s/^$PREFIX: //"; }

# Quita el job del spike y espera a que launchd lo dé de baja (remove es asíncrono).
stop_spike() {
  launchctl remove "$LABEL" 2>/dev/null || true
  wait_until 5 not launchctl list "$LABEL" >/dev/null 2>&1 || true
}
stop_app() { pkill -x zapdos 2>/dev/null || true; wait_until 5 not pgrep -xq zapdos || true; }
not() { ! "$@"; }
at_least() { [[ "$(count "$1")" -ge "$2" ]]; } # patrón, mínimo
wait_count() { wait_until "$3" at_least "$1" "$2"; } # patrón, mínimo, segundos
frontmost() { osa 'tell application "System Events" to get bundle identifier of first process whose frontmost is true'; }
front_is() { [[ "$(frontmost)" == "$1" ]]; }
wait_front() { wait_until "$2" front_is "$1"; } # bundle id, segundos
# La ventana es un panel no activante (ticket 17): recibe el teclado sin activar Zapdos, así
# que la app al frente sigue siendo la de origen. «Con foco» = la última línea `ventana` del
# log (hook de depuración) dice key=true y Zapdos (`$BUNDLE_ID`) no está al frente.
panel_key() { [[ "$(grep "^$PREFIX: ventana " "$LOG" | tail -1)" == *key=true* && "$(frontmost)" != "$BUNDLE_ID" ]]; }
wait_key() { wait_until "$1" panel_key; } # segundos
hidden() { grep "^$PREFIX: ventana " "$LOG" | tail -1 | grep -q oculta; }
wait_hidden() { wait_until "$1" hidden; } # segundos

# El diálogo del llavero (SecurityAgent) queda al frente: si el script sigue, el binario
# captura y pega sobre él. Se espera a que el usuario lo responda.
wait_keychain_dialog() {
  local warned=""
  # El diálogo no cambia la app «al frente»: se detecta por sus ventanas.
  while [[ "$(osa 'tell application "System Events" to count windows of (every process whose bundle identifier is "com.apple.SecurityAgent")' 2>/dev/null | tr -cd '1-9')" != "" ]]; do
    [[ -z "$warned" ]] && { say "Diálogo del llavero abierto: escribe tu contraseña y pulsa Always Allow. Espero…"; warned=1; }
    sleep 1
  done
}
# Un documento nuevo de TextEdit con `texto`, todo seleccionado.
new_doc() { # texto
  wait_keychain_dialog; open -a TextEdit; until pgrep -xq TextEdit; do sleep 0.2; done
  osa 'tell application "TextEdit" to activate' >/dev/null
  osa "tell application \"TextEdit\" to make new document with properties {text:\"$1\"}" >/dev/null
  wait_front com.apple.TextEdit 5 || true
  select_all; sleep 0.2   # la selección no deja rastro observable
}
doc_text() { osa 'tell application "TextEdit" to get text of front document'; }
close_doc() { osa 'tell application "TextEdit" to close front document saving no'; }

# Sale si falta la key real del proveedor en el llavero.
require_key() { # provider.id
  security find-generic-password -s zapdos -a "$1" >/dev/null 2>&1 \
    || { echo "Falta la key: security add-generic-password -U -s zapdos -a $1 -w"; exit 1; }
}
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

# ── Clipboard: RTF + PNG + tipo propio ──────────────────────────────────────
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
# Fila: los tipos con datos de `$OUT/clip-antes.txt` siguen idénticos.
clip_intact() { # nombre
  clip_fingerprint > "$OUT/clip-despues.txt"
  local lost; lost=$(grep -v ' nil$' "$OUT/clip-antes.txt" | grep -vxF -f "$OUT/clip-despues.txt" || true)
  row "$1" "$([[ -z "$lost" ]] && echo ✅ || echo ❌)" "${lost:-tipos con datos idénticos}"
}
