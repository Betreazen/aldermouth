#!/usr/bin/env bash
# Проверка наших текстур по целям стиля (tools/art/art_targets.json). Python — из Blender.
#   tools/art/art_check.sh <папка> [--manifest <json>] [--report <путь>]
#   tools/art/art_check.sh --external <папка>   внешняя сверка метрик (только локально, tools/local.env)
# Внешняя сверка печатает только в терминал: её вывод в файлы репозитория не пишется (план v2).
# Она справочная: код выхода всегда 0. Код выхода проверки: 0 — в цели, 1 — вне цели, 2 — ошибка.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
[ -f "$ROOT/tools/local.env" ] && . "$ROOT/tools/local.env"
BLENDER="${BLENDER:-<tools>/blender-5.3/blender.exe}"
if [[ "${1:-}" == --external ]]; then
  [[ -n "${ART_REF_CHECK:-}" && -n "${ART_REF_RANGES:-}" ]] || { echo "ART_REF_CHECK/ART_REF_RANGES не заданы в tools/local.env" >&2; exit 64; }
  [[ -d "${2:-}" ]] || { echo "Использование: $0 --external <папка>" >&2; exit 64; }
  for d in "$2"/*/; do
    [ -d "$d" ] || continue
    cls="$(basename "$d")"
    # shellcheck disable=SC2086
    $ART_REF_CHECK "$d" --ranges "$ART_REF_RANGES" --class "${cls#composite_}" || true
  done
  exit 0
fi
"$BLENDER" --background --factory-startup --python-exit-code 2 --python "$ROOT/tools/art/art_check.py" -- "$@"
