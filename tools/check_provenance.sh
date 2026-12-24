#!/usr/bin/env bash
# Проверка происхождения ассетов (М4).
#
#   tools/check_provenance.sh [папка ассетов]   по умолчанию game/assets
#
# 1. У каждого файла в папке ассетов есть ближайший PROVENANCE.toml вверх по папкам
#    (не выше корня ассетов). Служебные файлы не проверяются: *.import, *.uid,
#    PROVENANCE.toml, LICENSE*, README*.
# 2. В каждом PROVENANCE.toml есть source, license, date, ai_generated; license — из списка
#    ниже; при ai_generated = true есть tool и disclosure; при license = "CC-BY-4.0" есть
#    author (лицензия требует указать автора).
# Код выхода 1 при любой ошибке.
# TOML читается упрощённо, построчно: только ключи верхнего уровня вида ключ = "строка" или
# ключ = слово (true/false, число). Не поддерживаются: таблицы [..] (их ключи смешаются с верхним
# уровнем), многострочные строки и массивы, экранированные кавычки внутри строки. Повтор ключа
# ошибкой не считается — берётся последнее значение.
# Внутри циклов нет внешних команд: на Windows каждый запуск процесса дорог.
set -euo pipefail

# Разрешённые лицензии. "proprietary-own" — сделано в проекте; "higgsfield-terms" —
# ИИ-генерация Higgsfield по условиям сервиса. Новую лицензию добавлять только по решению. "elevenlabs-terms" — синтез речи ElevenLabs по условиям тарифа владельца.
ALLOWED_LICENSES=(CC0-1.0 CC-BY-4.0 MIT OFL-1.1 proprietary-own higgsfield-terms elevenlabs-terms)
REQUIRED_FIELDS=(source license date ai_generated)
AI_FIELDS=(tool disclosure)

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ASSETS="${1:-$ROOT/game/assets}"
ASSETS="${ASSETS%/}"
[[ -d "$ASSETS" ]] || { echo "Нет папки ассетов: $ASSETS" >&2; exit 2; }

errors=()
err() { errors+=("$1"); }

# toml_load <файл> — ключи верхнего уровня в массив TOML (значение без кавычек).
declare -A TOML=()
TOML_RE='^[[:space:]]*([A-Za-z0-9_]+)[[:space:]]*=[[:space:]]*("(.*)"|([A-Za-z0-9_.-]+))'
toml_load() {
  TOML=()
  local line
  while IFS= read -r line || [[ -n "$line" ]]; do
    line="${line%$'\r'}"
    [[ "$line" =~ $TOML_RE ]] && TOML["${BASH_REMATCH[1]}"]="${BASH_REMATCH[3]}${BASH_REMATCH[4]}"
  done < "$1"
  return 0
}

is_allowed_license() {
  local l
  for l in "${ALLOWED_LICENSES[@]}"; do [[ "$1" == "$l" ]] && return 0; done
  return 1
}

check_group() {  # check_group <PROVENANCE.toml>
  local name="${1#"$ASSETS"/}" field license date ai
  toml_load "$1"
  for field in "${REQUIRED_FIELDS[@]}"; do
    [[ -n "${TOML[$field]:-}" ]] || err "$name: нет поля $field"
  done
  license="${TOML[license]:-}"
  if [[ -n "$license" ]] && ! is_allowed_license "$license"; then
    err "$name: лицензия \"$license\" не из списка разрешённых (${ALLOWED_LICENSES[*]})"
  fi
  if [[ "$license" == "CC-BY-4.0" && -z "${TOML[author]:-}" ]]; then
    err "$name: license = \"CC-BY-4.0\", но нет поля author (лицензия требует указать автора)"
  fi
  date="${TOML[date]:-}"
  if [[ -n "$date" && ! "$date" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]]; then
    err "$name: date \"$date\" не в виде ГГГГ-ММ-ДД"
  fi
  ai="${TOML[ai_generated]:-}"
  case "$ai" in
    true)
      for field in "${AI_FIELDS[@]}"; do
        [[ -n "${TOML[$field]:-}" ]] || err "$name: ai_generated = true, но нет поля $field"
      done ;;
    false|"") ;;
    *) err "$name: ai_generated = \"$ai\", нужно true или false" ;;
  esac
}

# Группы: папки, где лежит PROVENANCE.toml.
declare -A group_dirs=()
groups=0
while IFS= read -r -d '' file; do
  group_dirs["${file%/*}"]=1
  groups=$((groups + 1))
  check_group "$file"
done < <(find "$ASSETS" -type f -name PROVENANCE.toml -print0)

# Покрытие: ближайший PROVENANCE.toml вверх по папкам, не выше корня ассетов.
files=0
while IFS= read -r -d '' file; do
  files=$((files + 1))
  dir="${file%/*}"
  while [[ -z "${group_dirs[$dir]:-}" ]]; do
    if [[ "$dir" == "$ASSETS" || "$dir" != "$ASSETS"/* ]]; then
      err "${file#"$ASSETS"/}: нет PROVENANCE.toml ни в этой папке, ни выше"
      break
    fi
    dir="${dir%/*}"
  done
done < <(find "$ASSETS" -type f \
  ! -name '*.import' ! -name '*.uid' ! -name PROVENANCE.toml ! -name 'LICENSE*' ! -name 'README*' \
  -print0)

if (( ${#errors[@]} > 0 )); then
  printf 'Происхождение ассетов: ошибок %d\n' "${#errors[@]}" >&2
  printf '  %s\n' "${errors[@]}" >&2
  printf 'Проверено %d файлов, %d групп.\n' "$files" "$groups" >&2
  exit 1
fi
printf 'Происхождение ассетов в порядке: проверено %d файлов, %d групп.\n' "$files" "$groups"
