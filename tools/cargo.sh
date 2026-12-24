#!/usr/bin/env bash
# Запуск cargo в рабочем пространстве rust/ под общим замком ПК как задача вида cpu:
# параллельно с другими сборками и GPU-работой, но не во время замера (см. tools/heavy.sh).
# Потоки не ограничены; CARGO_JOBS=N задаёт их число явно.
# Пример: tools/cargo.sh test --workspace
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
JOBS=()
if [[ -n "${CARGO_JOBS:-}" ]]; then JOBS=(-j "$CARGO_JOBS"); fi

cd "$ROOT/rust"
exec bash "$ROOT/tools/heavy.sh" cpu "cargo $*" -- cargo "$@" "${JOBS[@]}"
