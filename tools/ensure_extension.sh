#!/usr/bin/env bash
# Свежесть расширения: если исходники Rust (rust/crates/*/src/**, Cargo.toml, Cargo.lock,
# rust-toolchain.toml, rust/.cargo, build.rs крейтов) новее
# библиотеки game/bin/<stealth_godot> или её нет — сборка (tools/build_extension.sh) и импорт Godot.
# Без изменений ничего не делает. Зовут tools/check.sh --quick и tools/check_scripts.sh: после
# слияния ветки с новым gdext-классом одного `--import` мало, нужна и свежая библиотека.
#   GODOT=/путь/к/godot tools/ensure_extension.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
[ -z "${GODOT:-}" ] && [ -f tools/local.env ] && . tools/local.env
GODOT="${GODOT:-godot}"
. tools/extension_lib.sh

LIB="game/bin/$EXT_LIB"
if [ -f "$LIB" ]; then
  # Несуществующие пути (toolchain, .cargo, build.rs) пропускаются: find на них упал бы.
  sources=()
  for path in rust/Cargo.toml rust/Cargo.lock rust-toolchain.toml rust/rust-toolchain.toml rust/.cargo \
      rust/crates/*/Cargo.toml rust/crates/*/build.rs rust/crates/*/src; do
    [ -e "$path" ] && sources+=("$path")
  done
  newer="$(find "${sources[@]}" -newer "$LIB" -print -quit)"
  [ -z "$newer" ] && exit 0
  echo "расширение устарело ($newer новее $LIB) — сборка"
else
  echo "расширения нет ($LIB) — сборка"
fi
bash tools/build_extension.sh
echo "импорт Godot после сборки расширения"
mkdir -p game/reports
IMPORT_LOG="game/reports/ensure_extension_import.log"
if ! bash tools/heavy.sh cpu "godot import (расширение)" -- \
    timeout "${GODOT_TIMEOUT:-900}" "$GODOT" --headless --path game --import >"$IMPORT_LOG" 2>&1; then
  echo "импорт Godot не удался: godot --headless --path game --import; лог — $IMPORT_LOG:" >&2
  cat "$IMPORT_LOG" >&2
  exit 1
fi
