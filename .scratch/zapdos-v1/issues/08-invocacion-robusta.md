# 08: Invocación robusta

Parent: `.scratch/zapdos-v1/spec.md`

**What to build:** una Invocación que falla o se cancela nunca toca la selección ni el clipboard del usuario, y explica qué pasó en pocas palabras. La cancelación aborta el stream. Los errores HTTP se convierten en mensajes cortos. Los timeouts de conexión y de inactividad son configurables. El resultado se post-procesa: trim y, si el comando lo pide, `strip_code_fence`.

**Blocked by:** 06

**Status:** ready-for-agent

- [ ] Se puede cancelar una Invocación en vuelo; no se pega nada y el clipboard queda intacto
- [ ] 401 → «key inválida», 429 → «rate limit», 5xx → «proveedor caído», timeout → «tiempo agotado»
- [ ] Timeout de conexión (10 s) e idle del stream (60 s) configurables
- [ ] El resultado sale sin espacios sobrantes, y con `strip_code_fence = true` sin el envoltorio de bloque de código
- [ ] Tests de la Invocación con fakes: error del LLM sin pegar, cancelación sin pegar, restauración del clipboard ante cualquier error e idle timeout del adapter
