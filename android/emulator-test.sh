#!/usr/bin/env bash
# Installs both apps on a running Android emulator and uses them the way a person would.
# Usage: emulator-test.sh <folder for the pictures>
set -euo pipefail
out=$1
mkdir -p "$out"
home=io.github.arke0nexus.mobil.home
center=io.github.arke0nexus.mobil.center

picture() { sleep 3; adb exec-out screencap -p > "$out/$1.png"; }
# The app that has the screen, as "package/activity"
front() { adb shell dumpsys activity activities | grep -m1 -E 'ResumedActivity' | grep -oE '[a-z0-9_.]+/[A-Za-z0-9_.]+' | head -1; }
expect() {
    local got=""
    for _ in $(seq 20); do
        got=$(front || true)
        case "$got" in "$1"/*) echo "[PASS] $2 ($got)"; return ;; esac
        sleep 1
    done
    echo "[FAIL] $2: $got is in front"
    exit 1
}

# Right after the first start Android is still busy and may drop an installation
install() {
    for _ in 1 2 3 4 5 6; do
        adb install -r "$1" && return
        echo "installing again: $1"
        sleep 15
    done
    adb logcat -d -b crash | tail -40
    echo "[FAIL] $1 could not be installed"
    exit 1
}
install home/build/outputs/apk/debug/home-debug.apk
install center/build/outputs/apk/debug/center-debug.apk
adb logcat -c

adb shell cmd package set-home-activity "$home/.HomeActivity"
adb shell input keyevent KEYCODE_HOME
expect "$home" "the home key opens our home screen"
for _ in $(seq 20); do
    adb logcat -d -s MobilHome | grep -q 'apps: [1-9]' && break
    sleep 1
done
adb logcat -d -s MobilHome | grep 'apps: [1-9]'
picture emulator-home

adb shell input keyevent KEYCODE_BACK
expect "$home" "the back key does not leave the home screen"

adb shell am start -W -n "$center/.CenterActivity"
expect "$center" "the system centre opens"
picture emulator-center

adb shell input keyevent KEYCODE_HOME
expect "$home" "the home key comes back"

adb shell cmd uimode night yes
picture emulator-home-dark
adb shell cmd uimode night no

adb shell pm uninstall "$center"
sleep 3
adb logcat -d -s MobilHome | grep 'apps:' | tail -2

if adb logcat -d -b crash | grep -E "Process: io.github.arke0nexus"; then
    adb logcat -d -b crash
    echo "[FAIL] an app crashed"
    exit 1
fi
echo "[PASS] nothing crashed"
