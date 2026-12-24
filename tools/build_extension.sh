#!/usr/bin/env bash
# Собирает GDExtension и кладёт библиотеку туда, где её ищет game/stealth.gdextension.
# Использование: tools/build_extension.sh [debug|release]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROFILE="${1:-debug}"
case "$PROFILE" in
  debug) FLAGS=() ;;
  release) FLAGS=(--release) ;;
  *) echo "Профиль: debug или release" >&2; exit 64 ;;
esac

bash "$ROOT/tools/cargo.sh" build -p stealth_godot "${FLAGS[@]}"

. "$ROOT/tools/extension_lib.sh"
LIB="$EXT_LIB"

mkdir -p "$ROOT/game/bin"
# Одинаковую библиотеку не копируем: на Windows её держит любой запущенный Godot, и cp упал бы.
# Время файла обновляем: tools/ensure_extension.sh сравнивает его с исходниками.
if cmp -s "$ROOT/rust/target/$PROFILE/$LIB" "$ROOT/game/bin/$LIB"; then
  touch "$ROOT/game/bin/$LIB"
  echo "Готово: game/bin/$LIB ($PROFILE) уже актуальна"
  exit 0
fi
if ! cp "$ROOT/rust/target/$PROFILE/$LIB" "$ROOT/game/bin/$LIB"; then
  echo "game/bin/$LIB не заменить: возможно, её держит запущенный Godot — закрой редактор или игру и повтори" >&2
  exit 1
fi
echo "Готово: game/bin/$LIB ($PROFILE)"
