#!/bin/bash
# Boots the source-built shell image in QEMU, unlocks it and captures screenshots.
# Usage: taban/qemu-kabuk-test.sh <deploy-dir> [output-dir]
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
DEPLOY="${1:?usage: qemu-kabuk-test.sh <deploy-dir> [output-dir]}"
OUT="${2:-$DEPLOY/kabuk}"
MACHINE="${MACHINE:-qemux86-64}"
ROOTFS="$DEPLOY/mobil-image-shell-$MACHINE.rootfs.erofs-lz4"
PIN="$(sed -n 's/^pub const FACTORY_PIN: &str = "\([0-9]*\)";/\1/p' "$ROOT_DIR/uygulamalar/mobil/core/src/pin.rs")"
[ -s "$ROOTFS" ] || { echo "ERROR: missing $ROOTFS" >&2; exit 1; }

mkdir -p "$OUT"
TMP=$(mktemp -d)
QEMU_PID=""
trap '[ -z "$QEMU_PID" ] || kill "$QEMU_PID" 2>/dev/null || true; rm -rf "$TMP"' EXIT
truncate -s 1G "$TMP/data.img"
mkfs.ext4 -q -L mobil-veri "$TMP/data.img"

ACCEL=(-accel tcg -cpu max)
[ -w /dev/kvm ] && ACCEL=(-accel kvm -cpu host)
qemu-system-x86_64 "${ACCEL[@]}" -m 2048 -smp 4 -nodefaults -display none \
    -kernel "$DEPLOY/bzImage" \
    -append "root=/dev/vda rootfstype=erofs ro rootwait console=ttyS0 systemd.journald.forward_to_console=1" \
    -drive "file=$ROOTFS,format=raw,if=virtio,readonly=on" \
    -drive "file=$TMP/data.img,format=raw,if=virtio" \
    -device virtio-gpu-pci,xres=720,yres=1440 -device virtio-keyboard-pci -device virtio-tablet-pci \
    -serial "file:$OUT/seri.log" -qmp "unix:$TMP/qmp.sock,server,nowait" &
QEMU_PID=$!

python3 "$ROOT_DIR/taban/kabuk_test.py" "$TMP/qmp.sock" "$TMP" "$OUT" "$PIN"
