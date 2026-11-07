# Zapdos

## Desarrollo en macOS: firma

macOS asocia el permiso de Accesibilidad a la firma del binario. Si firmas cada compilación con la misma identidad, el permiso sobrevive a las recompilaciones. Para eso se usa un certificado auto-firmado de firma de código llamado **«Zapdos Dev»**, que se crea una sola vez por Mac. No se notariza.

### Crear el certificado (una vez)

Ejecuta el wizard, que te guía paso a paso:

```sh
./scripts/setup-firma-macos.sh
```

Si prefieres hacerlo a mano, sigue estos pasos:

1. Abre Acceso a Llaveros y ve a **Asistente para Certificados → Crear un certificado…**
2. Rellena los campos así: nombre `Zapdos Dev`, tipo de identidad **Raíz autofirmada** y tipo de certificado **Firma de código**. Guárdalo en el llavero «inicio de sesión».
3. Haz doble clic en el certificado y, en **Confiar → Firma de código**, elige **Confiar siempre**.
4. Comprueba que aparece:

   ```sh
   security find-identity -v -p codesigning
   ```

   La salida debe incluir `"Zapdos Dev"`.

### Firmar el spike tras compilar

Firma el binario después de cada `cargo build`:

```sh
codesign --force --sign "Zapdos Dev" <ruta-al-binario>
```

Concede Accesibilidad al binario firmado una sola vez, en Ajustes del Sistema → Privacidad y seguridad → Accesibilidad. Mientras lo vuelvas a firmar con «Zapdos Dev» tras cada recompilación, el permiso se mantiene.
