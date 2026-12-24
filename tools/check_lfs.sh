#!/usr/bin/env bash
# Ловушки Git LFS и импорта Godot.
#
#   tools/check_lfs.sh
#
# 1. Файлы, которые git хранит в LFS, в рабочем дереве — настоящие, а не указатели. По строкам
#    `git lfs ls-files`: `<oid> <*|-> <путь>`, где `-` — на месте файла лежит указатель (свежий
#    worktree без `git lfs checkout`). Godot на указателе тихо ломает импорт.
# 2. В индексе нет изменённых `*.import` без самого ассета (`путь.import` → `путь`): Godot
#    переписывает .import при импорте, и такие побочные правки не должны попадать в коммит.
#    Вне коммита (индекс пуст) проверка проходит.
# Код выхода 1 при любой находке, 2 — если нет git lfs.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

git lfs version >/dev/null 2>&1 || {
  echo "Нет git lfs: установи Git LFS (https://git-lfs.com) и выполни git lfs install" >&2
  exit 2
}

failed=0

# 1. Указатели вместо содержимого.
lfs_list="$(git lfs ls-files)"
pointers=()
while read -r _oid mark path; do
  [[ "$mark" == "-" ]] && pointers+=("$path")
done <<<"$lfs_list"
if (( ${#pointers[@]} > 0 )); then
  printf '%d файлов LFS — указатели, запусти git lfs checkout\n' "${#pointers[@]}" >&2
  printf '  %s\n' "${pointers[@]:0:10}" >&2
  (( ${#pointers[@]} > 10 )) && printf '  … и ещё %d\n' "$(( ${#pointers[@]} - 10 ))" >&2
  failed=1
fi

# 2. Побочные изменения .import в индексе.
declare -A staged=()
while IFS= read -r -d '' path; do
  staged["$path"]=1
done < <(git diff --cached --name-only -z)
stray=()
for path in "${!staged[@]}"; do
  [[ "$path" == *.import && -z "${staged[${path%.import}]:-}" ]] && stray+=("$path")
done
if (( ${#stray[@]} > 0 )); then
  printf 'побочные изменения импорта Godot: %s — верни: git restore --staged -- <файлы> && git checkout -- <файлы>\n' \
    "${stray[*]}" >&2
  failed=1
fi

(( failed == 0 )) || exit 1
printf 'LFS в порядке: %d файлов, указателей нет; побочных .import в индексе нет.\n' \
  "$(grep -c . <<<"$lfs_list" || true)"
