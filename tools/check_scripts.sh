#!/usr/bin/env bash
# Из скилла gdscript-knowledge (scripts/check_scripts.sh), проверено на Godot 4.7.2.
# Отличия от оригинала: запускается из любого места и проверяет проект game/ этого репозитория;
# при устаревшей библиотеке расширения сам её собирает (tools/ensure_extension.sh), а при устаревшем
# кеше классов сам один раз импортирует проект и повторяет проверку.
#
# Проверяет все .gd проекта game/ настоящим компилятором GDScript (через check_scripts.gd, Godot 4.5+).
# Проект должен быть импортирован (`godot --headless --path game --import`). Если проверка упала
# с «Identifier not declared / Could not find type» (новый class_name, свежий клон), скрипт
# выполняет импорт под замком ПК (tools/heavy.sh cpu) и проверяет ещё раз.
#   GODOT=/путь/к/godot tools/check_scripts.sh [каталог-исключение ...]
# По умолчанию исключаются .godot/ и addons/. Аргументы заменяют исключение addons/, а не дополняют его:
# `tools/check_scripts.sh addons tools` исключит оба каталога, `tools/check_scripts.sh none` проверит и аддоны.
# Код выхода 1, если хотя бы один скрипт не прошёл или проверка не смогла запуститься.
# Ошибки уровня Warn не ломают проверку: строгость задаётся уровнем Error в project.godot.
# В отличие от цикла с `--check-only`, не даёт ложных ошибок на обращения к автозагрузкам по имени.
set -u
godot="${GODOT:-godot}"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
checker="$here/check_scripts.gd"
cd "$here/../game" || { echo "no game/ project next to tools/" >&2; exit 1; }
excludes=("${@:-addons}")
find_args=(. -type f -name '*.gd' -not -path './.godot/*')
for dir in "${excludes[@]}"; do
  dir=${dir#./}
  find_args+=(-not -path "./${dir%/}/*")
done

list=$(mktemp)
trap 'rm -f "$list"' EXIT
find "${find_args[@]}" -exec bash -c 'for f; do printf "res://%s\0" "${f#./}"; done' _ {} + > "$list"
total=$(tr -cd '\0' < "$list" | wc -c | tr -d ' ')
[ "$total" -gt 0 ] || { echo "no .gd files to check"; exit 0; }

# check_once: прогон проверки → out, checked, failed.
# Пачки по 200 файлов, чтобы не упереться в лимит длины командной строки.
check_once() {
  out=$(xargs -0 -n 200 "$godot" --headless --path . -s "$checker" -- < "$list" 2>/dev/null)
  checked=$(printf '%s\n' "$out" | sed -n 's/^checked \([0-9]*\) scripts.*/\1/p' | awk '{s+=$1} END {print s+0}')
  failed=$(printf '%s\n' "$out" | sed -n 's/^checked [0-9]* scripts, \([0-9]*\) failed/\1/p' | awk '{s+=$1} END {print s+0}')
}
# Частая причина в быстром режиме (без импорта): кеш глобальных классов устарел
# (новый class_name, свежий клон или worktree).
stale_cache() {
  [ "$failed" -ne 0 ] && printf '%s\n' "$out" | grep -qE 'Identifier ("[^"]*" )?not (found|declared)|Could not find type'
}

# Самопочинка 1: библиотека расширения старше исходников Rust (слияние ветки с новым gdext-классом:
# одного импорта мало) — сборка и импорт до проверки (tools/ensure_extension.sh).
bash "$here/ensure_extension.sh" || exit 1

check_once
# Самопочинка 2: один раз импорт (меняет только .godot/, вне git) и повторная проверка.
if stale_cache; then
  echo "кеш классов устарел — импорт и повторная проверка"
  if bash "$here/heavy.sh" cpu "godot import (check_scripts)" -- \
      timeout "${GODOT_TIMEOUT:-900}" "$godot" --headless --path . --import >/dev/null 2>&1; then
    check_once
  else
    echo "импорт Godot не удался — показываю результат первой проверки" >&2
  fi
fi
printf '%s\n' "$out" | grep -E '^(FAIL|    )'
echo "checked $checked of $total scripts, $failed failed"
if stale_cache; then
  echo "Подсказка: новый class_name или свежий клон — запусти tools/check.sh (полный)" \
    "или godot --headless --path game --import и повтори." >&2
fi
if [ "$checked" -ne "$total" ]; then
  echo "checker did not process every file: needs Godot 4.5+ and a project imported with --import" >&2
  exit 1
fi
[ "$failed" -eq 0 ]
