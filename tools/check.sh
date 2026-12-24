#!/usr/bin/env bash
# Одна команда проверки проекта. Тот же скрипт — локально, в хуке и в CI.
#
#   tools/check.sh           все шаги
#   tools/check.sh --quick   свежесть расширения (сборка, если Rust новее библиотеки), происхождение
#                            ассетов, ловушки LFS, отчёт проверки текстур, fmt, clippy,
#                            проверка скриптов
#                            (для хука перед коммитом)
#
# Godot берётся из $GODOT (по умолчанию `godot`). Тяжёлые шаги идут под общим замком ПК
# (tools/heavy.sh cpu); cargo берёт замок сам через tools/cargo.sh.
# Свои скрипты вызываются через `bash`, чтобы не зависеть от бита исполнения в клоне.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
# Настройки машины (путь к Godot и т. п.) — в tools/local.env, файл вне git. Пример: GODOT=<tools>/godot/godot.exe
[ -f tools/local.env ] && . tools/local.env
GODOT="${GODOT:-godot}"
command -v "$GODOT" >/dev/null 2>&1 || { echo "Godot не найден: $GODOT. Задай GODOT или tools/local.env" >&2; exit 1; }
GODOT_TIMEOUT="${GODOT_TIMEOUT:-900}"
QUICK=0
case "${1:-}" in
  "") ;;
  --quick) QUICK=1 ;;
  *) echo "Использование: tools/check.sh [--quick]" >&2; exit 64 ;;
esac

step() { printf '\n=== %s ===\n' "$1"; }
godot_run() {  # godot_run "<что>" <аргументы Godot...>
  local what="$1"; shift
  bash tools/heavy.sh cpu "$what" -- timeout "$GODOT_TIMEOUT" "$GODOT" --headless --path game "$@"
}

if (( QUICK == 1 )); then
  # Устаревшая библиотека после слияния ветки с Rust-изменениями ломает проверку скриптов.
  step "свежесть расширения"
  GODOT="$GODOT" bash tools/ensure_extension.sh
fi

step "происхождение ассетов"
bash tools/check_provenance.sh

step "ловушки LFS"
bash tools/check_lfs.sh

step "отчёт проверки текстур"
bash tools/check_art_report.sh

step "cargo fmt --check"
bash tools/cargo.sh fmt --all --check

step "cargo clippy -D warnings"
bash tools/cargo.sh clippy --workspace --all-targets -- -D warnings

if (( QUICK == 0 )); then
  step "cargo test"
  bash tools/cargo.sh test --workspace

  step "сборка расширения"
  bash tools/build_extension.sh

  step "импорт Godot"
  godot_run "godot import" --import
fi

step "проверка скриптов"
GODOT="$GODOT" bash tools/heavy.sh cpu "check_scripts" -- bash tools/check_scripts.sh

if (( QUICK == 0 )); then
  step "тесты гавани (harbor_level_tests.gd)"
  godot_run "harbor_level_tests" -s res://tests/harbor_level_tests.gd

  step "GUT"
  mkdir -p game/reports  # GUT сам каталог для JUnit не создаёт
  rm -f game/reports/gut-junit.xml  # отчёт прошлого прогона не должен пройти сверку
  godot_run "gut" -s addons/gut/gut_cmdln.gd -gconfig=res://.gutconfig.json -gexit
  # GUT молча пропускает файл, который не разбирается: сверяем выполненные наборы с файлами.
  bash tools/check_gut_suites.sh game/reports/gut-junit.xml
fi

printf '\nВсе проверки пройдены%s.\n' "$([[ $QUICK == 1 ]] && echo ' (быстрые)' || true)"
