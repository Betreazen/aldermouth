#!/usr/bin/env bash
# Build the facade kit and/or render previews under this PC's shared heavy lock (tools/heavy.sh).
#   tools/blender/facade_kit/run_locked.sh build            # v1: textures + meshes + GLB (light, no lock needed)
#   tools/blender/facade_kit/run_locked.sh render [out_dir] [shots]   # v1, kind "cpu": runs alongside other jobs, not during measurements
#   tools/blender/facade_kit/run_locked.sh build2 [args]    # v2: вставки и обрамления -> game/assets/kit_facade (cpu)
#   tools/blender/facade_kit/run_locked.sh test2 [filter]   # v2: тесты в Blender (cpu); filter — подстрока имени теста
#   tools/blender/facade_kit/run_locked.sh textures2        # v2: текстуры — слой износа, крупная вариация, декали (cpu)
#   tools/blender/facade_kit/run_locked.sh render2 [out_dir] [shots]  # v2: превью (cpu); shots: catalog_openings,catalog,sample_house
# Env: BLENDER (default <tools>/blender-5.3/blender.exe), PREVIEW_ENGINE, PREVIEW_SCALE, HEAVY_WHO.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
BLENDER="${BLENDER:-<tools>/blender-5.3/blender.exe}"
BL=("$BLENDER" --background --factory-startup --python-exit-code 1)

cmd="${1:-build}"
case "$cmd" in
  build)
    "$BLENDER" --background --factory-startup --python "$HERE/build_kit.py" -- "${@:2}"
    ;;
  render)
    out="${2:-$HERE/_build/shots}"
    shots="${3:-}"
    extra=()
    [[ -n "$shots" ]] && extra=(--shots "$shots")
    "$ROOT/tools/heavy.sh" cpu "blender render previews" -- \
      "$BLENDER" --background "$HERE/_build/kit.blend" --python "$HERE/render_previews.py" -- --scale "${PREVIEW_SCALE:-100}" \
      --out "$out" --engine "${PREVIEW_ENGINE:-EEVEE}" "${extra[@]}"
    ;;
  build2)
    "$ROOT/tools/heavy.sh" cpu "blender build kit v2" -- "${BL[@]}" --python "$HERE/build_kit2.py" -- "${@:2}"
    ;;
  test2)
    "$ROOT/tools/heavy.sh" cpu "blender tests kit v2" -- "${BL[@]}" --python "$HERE/tests/run_tests.py" -- "${@:2}"
    ;;
  textures2)
    "$ROOT/tools/heavy.sh" cpu "blender textures kit v2" -- "${BL[@]}" --python "$HERE/build_textures2.py"
    ;;
  render2)
    out="${2:-$HERE/_build/shots}"
    shots="${3:-catalog_openings}"
    "$ROOT/tools/heavy.sh" cpu "blender render previews v2" -- "${BL[@]}" --python "$HERE/render_previews2.py" -- \
      --out "$out" --shots "$shots"
    ;;
  *)
    echo "usage: $0 build|render|build2|test2|textures2|render2 [args]" >&2
    exit 64
    ;;
esac
