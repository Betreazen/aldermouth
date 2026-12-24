#!/usr/bin/env bash
# Все тестовые файлы GUT выполнены.
#
#   tools/check_gut_suites.sh [отчёт JUnit]   по умолчанию game/reports/gut-junit.xml
#
# GUT молча пропускает тестовый файл, который не разбирается (неизвестный класс, опечатка): прогон
# пишет «All tests passed», а набор тестов пропал. Проверка сверяет множества: каждый файл
# `test_*.gd` под game/tests/gut (префикс, суффикс и подкаталоги — как в game/.gutconfig.json)
# должен быть набором `<testsuite name="tests/gut/…">` в отчёте JUnit этого прогона.
# Сверяются имена, а не число: внутренние классы и лишние наборы не прячут пропавший файл.
# Код выхода 1 — файл не выполнен или нет отчёта.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

report="${1:-game/reports/gut-junit.xml}"
[[ -s "$report" ]] || { echo "Нет отчёта GUT: $report (прогон не дошёл до конца?)" >&2; exit 1; }

expected="$(cd game && find tests/gut -type f -name 'test_*.gd' | LC_ALL=C sort -u)"
# Имя набора — путь файла; у внутреннего класса после .gd идёт его имя — отрезаем.
executed="$(grep -o '<testsuite name="[^"]*"' "$report" \
  | sed -e 's/^<testsuite name="//' -e 's/"$//' -e 's/^res:\/\///' -e 's/\.gd\..*$/.gd/' \
  | LC_ALL=C sort -u)"

missing="$(LC_ALL=C comm -23 <(printf '%s\n' "$expected") <(printf '%s\n' "$executed") | sed '/^$/d')"
total="$(printf '%s\n' "$expected" | sed '/^$/d' | wc -l | tr -d ' ')"

if [[ -n "$missing" ]]; then
  echo "GUT не выполнил тестовые файлы (ошибка разбора? смотри SCRIPT ERROR выше):" >&2
  sed 's/^/  /' <<<"$missing" >&2
  exit 1
fi
echo "GUT выполнил все тестовые файлы: $total"
