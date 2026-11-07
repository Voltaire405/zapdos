# 13: Ajustes — proveedores, keys y permisos

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** desde Ajustes (⌘, en el launcher o desde el menú) el usuario puede:
- ver sus proveedores;
- guardar y probar la API key de cada uno en el Keychain, sin que la key llegue nunca de vuelta al WebView;
- ver la ruta de `commands.toml` con el botón «abrir en editor»;
- configurar los retardos de restauración del clipboard y los timeouts.

Al arrancar sin permiso de Accesibilidad se muestra un onboarding con un botón que abre *Privacidad y seguridad → Accesibilidad*. Un sondeo periódico de `AXIsProcessTrusted` detecta la revocación.

**Blocked by:** 09, 12

**Status:** ready-for-agent

- [ ] Guardar una key y pulsar «Probar» confirma la conexión o muestra el error mapeado
- [ ] El WebView solo recibe «hay key» o «no hay key»; nunca el valor
- [ ] Sin permiso, el onboarding abre el panel correcto de Ajustes del Sistema
- [ ] Revocar el permiso con la app abierta pone el icono en `attention` en ≤ 5 s
- [ ] Los retardos y timeouts editados se aplican sin reiniciar
