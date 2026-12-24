#!/usr/bin/env bash
# Отчёт проверки текстур набора фасадов свежий и зелёный (без Python: Git Bash и Linux CI).
# Отчёт пишет tools/art/art_check.py --report game/assets/kit_facade/art_report (план v2).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REPORT="$ROOT/game/assets/kit_facade/art_report.tsv"
[ -f "$REPORT" ] || { echo "нет набора v2 — пропуск"; exit 0; }
bad=0
rows=0
while IFS=$'\t' read -r path sum ok; do
  ok="${ok%$'\r'}"
  [[ -z "$path" || "$path" == path ]] && continue
  rows=$((rows + 1))
  f="$ROOT/$path"
  [ -f "$f" ] || { echo "нет файла из отчёта: $path"; bad=1; continue; }
  head -c 40 "$f" | grep -q "^version https://git-lfs" && { echo "указатель LFS вместо файла: $path (git lfs checkout)"; bad=1; continue; }
  [[ "$(sha256sum "$f" | cut -d' ' -f1)" == "$sum" ]] || { echo "отчёт устарел: $path (tools/blender/facade_kit/run_locked.sh check2)"; bad=1; }
  [[ "$ok" == ok ]] || { echo "вне цели стиля: $path"; bad=1; }
done < "$REPORT"
(( rows > 0 )) || { echo "отчёт пуст: $REPORT"; bad=1; }
(( bad == 0 )) && echo "отчёт свежий и зелёный, текстур: $rows"
exit $bad
