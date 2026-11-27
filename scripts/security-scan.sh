#!/usr/bin/env bash
# Corre `safe-anything .` y falla ante cualquier hallazgo que no esté en
# .safe-anything-accepted (una línea `crate@versión ID-del-advisory`).
# Uso: ./scripts/security-scan.sh
set -euo pipefail

cd "$(dirname "$0")/.."

# OSV.dev corta la conexión de forma intermitente; si no respondió, cero
# hallazgos significaría «no se pudo comprobar», no «limpio».
for _ in 1 2 3; do
  report=$(safe-anything . --json)
  status=$(jq -r '.dependency_check.status' <<<"$report")
  [ "$status" = "done" ] && break
done
if [ "$status" != "done" ]; then
  echo "La consulta de dependencias no terminó: $(jq -c .dependency_check <<<"$report")" >&2
  exit 2
fi

found=$(jq -r '
  .findings[]
  | if .rule == "dependency.known-vulnerability"
    then (.snippet | sub(" \\(.*"; "")) as $pkg
      | (.message | [match("RUSTSEC-[0-9]+-[0-9]+|GHSA-[0-9a-z-]+|CVE-[0-9]+-[0-9]+"; "g").string] | unique[])
      | "\($pkg) \(.)"
    else "\(.rule) \(.path):\(.line) \(.message)"
    end' <<<"$report" | sort -u)
accepted=$(grep -vE '^\s*(#|$)' .safe-anything-accepted | sort -u)

new=$(comm -23 <(echo "$found") <(echo "$accepted"))
stale=$(comm -13 <(echo "$found") <(echo "$accepted"))

if [ -n "$stale" ]; then
  echo "Entradas obsoletas en .safe-anything-accepted (ya no aparecen, bórralas):" >&2
  echo "$stale" >&2
fi
if [ -n "$new" ]; then
  echo "Hallazgos sin aceptar:" >&2
  echo "$new" >&2
  exit 1
fi
echo "safe-anything: sin hallazgos nuevos ($(grep -c . <<<"$accepted") aceptados)."
