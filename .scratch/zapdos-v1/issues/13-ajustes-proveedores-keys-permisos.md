# 13: Ajustes — proveedores, keys y permisos

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** desde Ajustes (⌘, en el launcher o desde el menú) el usuario puede:
- ver sus proveedores;
- guardar y probar la API key de cada uno en el Keychain, sin que la key llegue nunca de vuelta al WebView;
- ver la ruta de `commands.toml` con el botón «abrir en editor»;
- configurar los retardos de restauración del clipboard y los timeouts.

Al arrancar sin permiso de Accesibilidad se muestra un onboarding con un botón que abre *Privacidad y seguridad → Accesibilidad*. Un sondeo periódico de `AXIsProcessTrusted` detecta la revocación.

**Blocked by:** 09, 12

**Status:** resolved

- [x] Guardar una key y pulsar «Probar» confirma la conexión o muestra el error mapeado
- [x] El WebView solo recibe «hay key» o «no hay key»; nunca el valor
- [x] Sin permiso, el onboarding abre el panel correcto de Ajustes del Sistema
- [x] Revocar el permiso con la app abierta pone el icono en `attention` en ≤ 5 s
- [x] Los retardos y timeouts editados se aplican sin reiniciar

## Comments

2026-11-07: resuelto en spec/zapdos-v1. Verificado con `./scripts/e2e-fase2.sh` (17 ✅ + launcher escrito a mano) y `./scripts/e2e-icono.sh` (55/55 ✅), tras el panel no activante (ticket 17) y las keys de prueba por archivo (0273cb9, a1e7791).
