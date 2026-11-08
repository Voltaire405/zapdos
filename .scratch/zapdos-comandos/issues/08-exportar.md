# 08: Exportar comandos

Parent: `.scratch/zapdos-comandos/spec.md`

**What to build:** la fila «Exportar comandos» del launcher guarda todos los comandos, y ⌘K → Exportar sobre un comando guarda solo ese. Las dos abren el panel nativo de guardar, con el nombre sugerido `zapdos-commands.json` o el nombre del comando.

El JSON tiene la forma de Raycast (`title`, `prompt`, `model`, `outputBehavior`, `creativity: "none"`) más campos de Zapdos que Raycast ignora: esfuerzo y atajo. Así, exportar e importar en Zapdos conserva el comando completo.

**Blocked by:** 05, 07

**Status:** ready-for-agent

- [ ] Viaje de ida y vuelta en `config`: exportar y luego importar da comandos iguales (nombre, prompt, modelo, esfuerzo, acción, atajo).
- [ ] El JSON exportado de un comando sin campos de Zapdos es importable por el importador del ticket 07 como si viniera de Raycast.
- [ ] e2e mediante gancho, con la ruta del archivo en lugar del panel: exportar todos y exportar uno; los archivos existen y se pueden leer.
