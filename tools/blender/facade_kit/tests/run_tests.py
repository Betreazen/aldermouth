"""Раннер тестов генератора фасадов в Blender: импортирует все test_*.py своей папки и гоняет функции test_*.

    blender --background --factory-startup --python-exit-code 1 --python tools/blender/facade_kit/tests/run_tests.py
    [-- <подстрока имени теста>]
Код выхода 1 при любом падении или если не нашлось ни одного теста (без --python-exit-code 1 Blender вернёт 0).
"""
import importlib
import os
import sys
import time
import traceback

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.dirname(HERE))


def main(only: str):
    fails = 0
    total = 0
    for fname in sorted(os.listdir(HERE)):
        if not (fname.startswith("test_") and fname.endswith(".py")):
            continue
        mod = importlib.import_module(fname[:-3])
        for name in sorted(n for n in dir(mod) if n.startswith("test_") and only in n):
            fn = getattr(mod, name)
            if not callable(fn):
                continue
            total += 1
            t0 = time.time()
            try:
                fn()
                print("ok  ", fname, name, "%.1f с" % (time.time() - t0))
            except Exception:  # noqa: BLE001 — раннер печатает любое падение и идёт дальше
                fails += 1
                print("FAIL", fname, name)
                traceback.print_exc()
    print("[tests] %d из %d прошли" % (total - fails, total))
    sys.exit(1 if fails or not total else 0)


main(sys.argv[sys.argv.index("--") + 1] if "--" in sys.argv[:-1] else "")
