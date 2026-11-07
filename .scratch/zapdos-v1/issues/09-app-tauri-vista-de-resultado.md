# 09: App Tauri — atajo de comando → vista de resultado → Enter pega

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** el primer corte de la app real (ADR-0001). Zapdos arranca como app residente: Accessory, sin Dock ni ⌘Tab, instancia única y un icono de estado mínimo con «Salir». Registra los atajos de los comandos de `commands.toml`. Al pulsar uno:
1. se captura el destino y la entrada;
2. la ventana precreada se muestra con foco en la vista de resultado, con el título del comando y el stream en vivo (markdown);
3. Enter ejecuta la acción primaria (`output = paste|copy`). Pegar oculta la ventana, devuelve el foco al destino, lo verifica (reintentos ~300 ms), pega y restaura el clipboard. Si el foco no vuelve, copia y avisa «Resultado copiado al portapapeles»;
4. Esc cancela y cierra sin tocar nada.

Los tokens llegan al WebView por eventos de Tauri; el WebView nunca ve keys ni hace HTTP.

**Blocked by:** 08

**Status:** resolved

- [ ] La app firmada con «Zapdos Dev» arranca sin icono en el Dock ni en ⌘Tab; una segunda instancia termina sin crear otro icono
- [ ] El atajo de un comando muestra la vista de resultado sobre apps en pantalla completa, en el tercio superior del monitor del cursor
- [ ] Enter con `output = paste` reemplaza la selección original en TextEdit y Chrome, y el clipboard queda restaurado
- [ ] Con `output = copy`, Enter deja el resultado en el clipboard y avisa
- [ ] Si el destino no recupera el foco, se copia y se avisa; nunca se pega en otra ventana
- [ ] Esc durante el stream cancela; no se pega nada y el clipboard queda intacto
- [ ] El WebView solo recibe eventos de stream y estado; ninguna key cruza el puente

## Comments

2026-11-07: resuelto en spec/zapdos-v1. Verificado con `./scripts/e2e-fase2.sh` (17 ✅ + launcher escrito a mano) y `./scripts/e2e-icono.sh` (55/55 ✅), tras el panel no activante (ticket 17) y las keys de prueba por archivo (0273cb9, a1e7791).
