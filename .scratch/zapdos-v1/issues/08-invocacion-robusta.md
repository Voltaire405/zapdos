# 08: Invocación robusta

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** una Invocación que falla o se cancela nunca toca la selección ni el clipboard del usuario, y explica qué pasó en pocas palabras. La cancelación aborta el stream. Los errores HTTP se convierten en mensajes cortos. Los timeouts de conexión y de inactividad son configurables. El resultado se post-procesa: trim y, si el comando lo pide, `strip_code_fence`.

**Blocked by:** 06

**Status:** resolved

- [x] Se puede cancelar una Invocación en vuelo; no se pega nada y el clipboard queda intacto
- [x] 401 → «key inválida», 429 → «rate limit», 5xx → «proveedor caído», timeout → «tiempo agotado»
- [x] Timeout de conexión (10 s) e idle del stream (60 s) configurables
- [x] El resultado sale sin espacios sobrantes, y con `strip_code_fence = true` sin el envoltorio de bloque de código
- [x] Tests de la Invocación con fakes: error del LLM sin pegar, cancelación sin pegar, restauración del clipboard ante cualquier error e idle timeout del adapter

## Comments

2026-11-07: cancelación real verificada con `./scripts/e2e-fase1.sh anthropic`: segundo ⌃⌥U a los 2 s → resultado=Cancelled, documento intacto, sin pegar. Pegado desde el hilo separado verificado (pegado_ms=6.4). Timeouts configurables solo en código (`with_timeouts`); exponerlos al usuario queda para el ticket 13.
