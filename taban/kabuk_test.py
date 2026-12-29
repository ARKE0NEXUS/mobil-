#!/usr/bin/env python3
"""Drives the shell image in QEMU: lock screen -> PIN -> home screen -> sleep -> power key.

Usage: kabuk_test.py <qmp-socket> <work-dir> <output-dir> <pin>
"""
import os
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "scripts"))
from qemu_qmp import Qmp, brightness, diff, stable_diff  # noqa: E402


def wait_stable(qmp, limit, accept):
    """Returns the first settled frame for which accept(frame) holds, else (None, last frame)."""
    deadline = time.time() + limit
    prev = None
    while time.time() < deadline:
        time.sleep(3)
        img = qmp.screenshot()
        if prev is not None and stable_diff(img, prev) < 1.0 and accept(img):
            return True, img
        prev = img
    return False, prev


def main():
    qmp_path, work_dir, out_dir, pin = sys.argv[1:5]
    os.makedirs(out_dir, exist_ok=True)
    qmp = Qmp(qmp_path, work_dir)
    results = []

    def record(name, ok, img):
        img.save(os.path.join(out_dir, name + ".png"))
        results.append(ok)
        print(f"  [{'PASS' if ok else 'FAIL'}] {name} (brightness={brightness(img):.1f})", flush=True)

    # The console stays almost black; both shell screens use a bright wallpaper
    ok, lock = wait_stable(qmp, 240, lambda img: brightness(img) > 60)
    record("01_kilit", ok, lock)
    if ok:
        for digit in "999999":
            qmp.key(digit)
            time.sleep(0.25)
        qmp.key("ret")
        time.sleep(6)
        img = qmp.screenshot()
        record("02_yanlis_pin", stable_diff(img, lock) < 12.0, img)
        time.sleep(3)
        for digit in pin:
            qmp.key(digit)
            time.sleep(0.25)
        qmp.key("ret")
        ok, home = wait_stable(qmp, 60, lambda img: brightness(img) > 60 and diff(img, lock) > 12.0)
        record("03_ana_ekran", ok, home)
        # Untouched, the phone locks itself and turns the screen off after a minute
        ok, dark = wait_stable(qmp, 100, lambda img: brightness(img) < 40)
        record("04_ekran_kapali", ok, dark)
        qmp.key("power")
        ok, awake = wait_stable(qmp, 20, lambda img: brightness(img) > 60 and diff(img, lock) < 12.0)
        record("05_guc_tusu", ok, awake)
    print(f"RESULT: {sum(results)} passed, {len(results) - sum(results)} failed", flush=True)
    return 0 if len(results) == 5 and all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
