#!/usr/bin/env bash
# Запускает команду под общим замком ПК (<pc-lock>\heavy.ps1, правила — в <pc-lock>\README.md).
#
#   tools/heavy.sh <cpu|gpu|measure> "<что>" [--minutes N] -- <команда> [аргументы...]
#
# cpu     — сборки, тесты, генерация, импорт: параллельно с чем угодно, кроме замера.
# gpu     — нейросети на видеокарте: одна такая задача за раз, параллельно с cpu.
# measure — FPS, бенчмарки, тайминги: одна на весь ПК, ждёт тихого ПК.
#           Не вкладывать замер внутрь другой задачи под heavy.sh: он будет ждать её саму
#           (вложенный measure или gpu скрипт отклоняет, вложенный cpu идёт под уже взятым замком).
# Имя в замке — HEAVY_WHO или game-engine-<pid>; доля снимается сама, если процесс умер.
# На машине без <pc-lock> команда просто запускается.
set -euo pipefail

if (( $# < 3 )); then
  echo "Использование: tools/heavy.sh <cpu|gpu|measure> \"<что>\" [--minutes N] -- <команда>..." >&2
  exit 64
fi
KIND="$1"; WHAT="$2"; shift 2
case "$KIND" in cpu|gpu|measure) ;; *) echo "Вид задачи: cpu, gpu или measure" >&2; exit 64 ;; esac
MINUTES=60
if [[ "${1:-}" == --minutes ]]; then MINUTES="$2"; shift 2; fi
[[ "${1:-}" == -- ]] && shift

# Вложенный вызов: эта же цепочка процессов уже держит долю или замок (HEAVY_HELD ставит внешний вызов).
# Брать второй раз нельзя: внутренний ждал бы очередь, а стоящий в ней замер ждал бы внешний вызов.
# cpu внутри чего угодно — просто запускается под уже взятым; gpu и measure внутри — отказ.
if [[ -n "${HEAVY_HELD:-}" ]]; then
  if [[ "$KIND" == cpu ]]; then exec "$@"; fi
  echo "tools/heavy.sh: «$WHAT» ($KIND) запущен внутри задачи, которая уже держит замок ($HEAVY_HELD)." >&2
  echo "Вложенный $KIND ждал бы сам себя. Запустите внешнюю команду без tools/heavy.sh" >&2
  echo "(например, tools/check.sh: его шаги сами берут замок)." >&2
  exit 64
fi
export HEAVY_HELD="$KIND"

HEAVY="${HEAVY_PS1:-<pc-lock>/heavy.ps1}"
if [[ ! -f "$HEAVY" ]] || ! command -v pwsh >/dev/null 2>&1; then
  exec "$@"
fi

WINPID="$(cat "/proc/$$/winpid" 2>/dev/null || echo 0)"
WHO="${HEAVY_WHO:-game-engine-$WINPID}"
pwsh -NoProfile -File "$HEAVY" take -Who "$WHO" -What "$WHAT" -Kind "$KIND" \
  -Minutes "$MINUTES" -HolderPid "$WINPID" >&2 || { echo "Замок ($KIND) не взят" >&2; exit 75; }
trap 'pwsh -NoProfile -File "$HEAVY" release -Who "$WHO" >/dev/null 2>&1 || true' EXIT INT TERM
"$@"
