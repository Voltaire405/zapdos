# Zapdos

## Desarrollo en macOS: firma

macOS asocia el permiso de Accesibilidad a la firma del binario. Si firmas cada compilación con la misma identidad, el permiso sobrevive a las recompilaciones. Para eso se usa un certificado auto-firmado de firma de código llamado **«Zapdos Dev»**, que se crea una sola vez por Mac. No se notariza.

### Crear el certificado (una vez)

Ejecuta el wizard. Genera el certificado con `openssl`, lo importa al llavero login con `security import` y lo marca de confianza para firma de código con `security add-trusted-cert`. Solo te pide tu contraseña del Mac en un diálogo del sistema:

```sh
./scripts/setup-firma-macos.sh
```

El wizard es idempotente: si «Zapdos Dev» ya existe, no crea otro. Al terminar, comprueba que aparece:

```sh
security find-identity -v -p codesigning
```

La salida debe incluir `"Zapdos Dev"`.

### Firmar el spike tras compilar

Firma el binario después de cada `cargo build`:

```sh
codesign --force --sign "Zapdos Dev" target/debug/zapdos-spike
```

Concede Accesibilidad al binario firmado una sola vez, en **System Settings → Privacy & Security → Accessibility**. La primera vez, macOS puede preguntar si `codesign` puede usar la clave: elige **Always Allow**. Mientras lo vuelvas a firmar con «Zapdos Dev» tras cada recompilación, el permiso se mantiene.

## Limitaciones del sistema operativo

- **Solo macOS en esta primera entrega.** El código de Windows (bandeja, UIA, SendInput) queda para una fase posterior; en otros sistemas el binario solo avisa y termina.
- **El icono puede quedar oculto bajo el notch.** En los MacBook con notch, si la barra de menús está llena, macOS esconde los iconos que no caben detrás de la cámara sin avisar. Libera espacio en la barra o abre Zapdos con el atajo del launcher.
- **El llavero vuelve a pedir «Always Allow» tras cada recompilación o actualización.** La firma auto-firmada «Zapdos Dev» mantiene el permiso de Accesibilidad, pero cada build cambia el cdhash del binario y el llavero lo trata como otra app: la primera lectura de cada key vuelve a mostrar su diálogo.
- **Escribir en el launcher no se puede automatizar con System Events.** El panel recibe el teclado sin activar Zapdos, así que `keystroke` de AppleScript va a la app de delante, no al launcher. Las pruebas lo conducen con los ganchos de depuración (`--icono=`, `--settings=`, `--hotkey=`).
