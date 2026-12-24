"""Текстуры набора фасадов v2: точка входа команды run_locked.sh textures2.
Сейчас строит слой износа (карта крупной вариации, грязь, атлас декалей, decals.json);
живописная обработка материалов подключается сюда же.

    blender --background --factory-startup --python-exit-code 1 --python tools/blender/facade_kit/build_textures2.py
"""
import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

from kit_lib import wear  # noqa: E402

ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))

if __name__ == "__main__":
    t0 = time.time()
    for path in wear.build(wear.load_wear_params(), ROOT):
        print("записано:", path)
    print("износ готов за %.1f с" % (time.time() - t0))
