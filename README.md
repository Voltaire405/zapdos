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

Concede Accesibilidad al binario firmado una sola vez, en Ajustes del Sistema → Privacidad y seguridad → Accesibilidad. La primera vez, macOS puede preguntar si `codesign` puede usar la clave: elige **Always Allow**. Mientras lo vuelvas a firmar con «Zapdos Dev» tras cada recompilación, el permiso se mantiene.
