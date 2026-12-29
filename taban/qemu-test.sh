#!/bin/bash
# Boots the source-built base in QEMU and checks the self-test output:
#   first boot, persistence, factory reset (two boots), and a boot without a data disk
# Usage: taban/qemu-test.sh <deploy-dir> [log-dir]  (IMAGE=mobil-image-shell tests the shell image)
set -euo pipefail
DEPLOY="${1:?usage: qemu-test.sh <deploy-dir> [log-dir]}"
LOGS="${2:-$DEPLOY/qemu-logs}"
MACHINE="${MACHINE:-qemux86-64}"
IMAGE="${IMAGE:-mobil-image-base}"
BOOT_TIMEOUT="${BOOT_TIMEOUT:-240}"

KERNEL="$DEPLOY/bzImage"
ROOTFS="$DEPLOY/$IMAGE-$MACHINE.rootfs.erofs-lz4"
for f in "$KERNEL" "$ROOTFS"; do
    [ -s "$f" ] || { echo "ERROR: missing $f" >&2; exit 1; }
done

mkdir -p "$LOGS"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
truncate -s 512M "$TMP/data.img"
mkfs.ext4 -q -L mobil-veri "$TMP/data.img"

ACCEL=(-accel tcg -cpu max)
[ -w /dev/kvm ] && ACCEL=(-accel kvm -cpu host)

PASS=0; FAIL=0
ok() { PASS=$((PASS + 1)); echo "  [PASS] $1"; }
bad() { FAIL=$((FAIL + 1)); echo "  [FAIL] $1"; }
expect() { local label="$1"; shift; if "$@"; then ok "$label"; else bad "$label"; fi; }

boot() { # boot <name> [extra qemu args]
    local name="$1" log="$LOGS/$1.log"; shift
    echo "== $name"
    timeout "$BOOT_TIMEOUT" qemu-system-x86_64 "${ACCEL[@]}" -m 1024 -smp 2 -nographic -no-reboot \
        -kernel "$KERNEL" \
        -append "root=/dev/vda rootfstype=erofs ro rootwait console=ttyS0 ${SELFTEST:-mobil.selftest}" \
        -drive "file=$ROOTFS,format=raw,if=virtio,readonly=on" -device virtio-gpu-pci "$@" \
        < /dev/null > "$log" 2>&1 || echo "  qemu exit status $?"
    tr -d '\r' < "$log" | grep -aoE 'MOBIL-TEST .*' > "$LOGS/$name.txt" || true
    sed 's/^/    /' "$LOGS/$name.txt"
    expect "$name: self-test completed" grep -q '^MOBIL-TEST done' "$LOGS/$name.txt"
    # shellcheck disable=SC2016
    expect "$name: no failed check" bash -c '! grep -qE "^MOBIL-TEST [a-z-]+ fail" "$1"' _ "$LOGS/$name.txt"
}
info() { grep -oE "$2=[^ ]*" "$LOGS/$1.txt" | head -n1 | cut -d= -f2; }

DATA=(-drive "file=$TMP/data.img,format=raw,if=virtio")
boot first "${DATA[@]}"
expect "first: data partition is ext4" [ "$(info first data)" = ext4 ]
boot second "${DATA[@]}"
expect "second: /var persisted (boot count 2)" [ "$(info second boots)" = 2 ]
expect "second: machine-id persisted" [ "$(info first machine)" = "$(info second machine)" ]
SELFTEST=mobil.selftest=reset boot reset-request "${DATA[@]}"
boot after-reset "${DATA[@]}"
expect "after-reset: /var was erased (boot count 1)" [ "$(info after-reset boots)" = 1 ]
expect "after-reset: new machine-id" [ "$(info first machine)" != "$(info after-reset machine)" ]
boot no-data
expect "no-data: falls back to temporary storage" [ "$(info no-data data)" = tmpfs ]

echo "RESULT: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
