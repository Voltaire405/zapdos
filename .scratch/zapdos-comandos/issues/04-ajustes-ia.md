# 04: Ajustes «IA» y acceso desde el launcher

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** la sección «Proveedores» de Ajustes pasa a llamarse «IA» y tiene:
- un campo para la key de Anthropic: pegarla con ⌘V, guardarla en el llavero, borrarla;
- el selector del modelo predeterminado, que escribe `default_model` en el toml.

Al guardar la key, Zapdos la comprueba con `GET /v1/models` y muestra «Key válida», «Key inválida (401)» o «No se pudo comprobar (sin red)»; en este último caso la guarda igual. La key nunca llega al WebView ni se muestra después de guardarla.

Se llega a Ajustes desde la fila «Ajustes» del launcher, con ⌘, mientras el launcher está abierto y desde el icono de estado. Si se ejecuta un comando sin key, el resultado dice «Configura tu key de Anthropic» y Enter abre Ajustes en «IA».

Se verifica de punta a punta que el atajo del launcher se cambia en Ajustes → Atajos y funciona al momento.

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] Validación de la key en el adapter Anthropic contra un servidor HTTP local: 200 → válida, 401 → inválida, sin conexión → no comprobada. La key no aparece en errores ni en el log.
- [ ] `e2e-icono.sh`:
  - guardar la key por gancho de depuración no expone la key al WebView;
  - cambiar el modelo predeterminado actualiza el toml conservando sus comentarios;
  - la fila «Ajustes» y ⌘, abren Ajustes.
- [ ] e2e: un comando sin key muestra el aviso, y Enter abre Ajustes en «IA».
- [ ] e2e: cambiar el atajo del launcher por gancho y abrirlo con el nuevo atajo; el anterior deja de responder.
