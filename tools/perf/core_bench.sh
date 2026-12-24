#!/usr/bin/env bash
# Замер такта ядра: сборка под долей cpu, прогон под замком measure,
# сравнение с базой и бюджетом tools/perf/budgets.toml. Не проверка: код выхода от превышения
# не меняется, в CI не запускается.
#
#   tools/perf/core_bench.sh                 сравнение с базой tools/perf/core_tick_baseline.json
#   tools/perf/core_bench.sh --save-base     записать новую базу (только по решению о смене базы)
#   tools/perf/core_bench.sh --save F        записать сводку ещё и в F (A/A: первый прогон)
#   tools/perf/core_bench.sh --base F        сравнить с F вместо базы (A/A: второй прогон)
#   tools/perf/core_bench.sh --no-base       без сравнения с базой (другая машина)
#   ... -- <аргументы criterion>             например: -- --save-baseline m21a
#
# PERF_MACHINE=weak — бюджет слабой машины (по умолчанию dev_pc).
# Внутри замка cargo зовётся напрямую: tools/cargo.sh берёт долю cpu и ждал бы этот же замок.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BASE="$ROOT/tools/perf/core_tick_baseline.json"
SAVE=""
CRITERION=()
while (( $# > 0 )); do
  case "$1" in
    --save-base) SAVE="$BASE"; BASE=""; shift ;;
    --save) SAVE="${2:?--save: файл}"; shift 2 ;;
    --base) BASE="${2:?--base: файл}"; shift 2 ;;
    --no-base) BASE=""; shift ;;
    --) shift; CRITERION=("$@"); break ;;
    *) echo "Неизвестный аргумент: $1 (см. шапку tools/perf/core_bench.sh)" >&2; exit 64 ;;
  esac
done
# Файлы — абсолютными путями: бенчмарк работает из каталога крейта.
abs() { [[ -z "$1" || "$1" == /* || "$1" == [A-Za-z]:* ]] && echo "$1" || echo "$PWD/$1"; }
BASE="$(abs "$BASE")"
SAVE="$(abs "$SAVE")"

bash "$ROOT/tools/cargo.sh" bench -p stealth_core --bench core_tick --no-run
cd "$ROOT/rust"
export PERF_BASE="$BASE" PERF_SAVE="$SAVE"
exec bash "$ROOT/tools/heavy.sh" measure "core_tick bench (M21a)" -- \
  cargo bench -p stealth_core --bench core_tick -- "${CRITERION[@]}"
