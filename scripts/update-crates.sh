#!/bin/bash
# Writes the Yocto crate list of the Rust apps from Cargo.lock (names, versions, checksums).
# Usage: scripts/update-crates.sh [--check]   (--check fails when the list is out of date)
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
LOCK=uygulamalar/mobil/Cargo.lock
OUT=taban/meta-mobil/dynamic-layers/shell/mobil-apps/mobil-apps-crates.inc

list() {
    echo "# Generated from $LOCK by scripts/update-crates.sh"
    echo
    echo 'SRC_URI += " \'
    tr -d '\r' < "$LOCK" | awk -F'"' '
        /^name = /     { name = $2 }
        /^version = /  { version = $2 }
        /^checksum = / { uri[++n] = "    crate://crates.io/" name "/" version " \\"
                         sum[n] = "SRC_URI[" name "-" version ".sha256sum] = \"" $2 "\"" }
        END { for (i = 1; i <= n; i++) print uri[i]
              print "\"\n"
              for (i = 1; i <= n; i++) print sum[i] }'
}

if [ "${1:-}" = --check ]; then
    list | cmp -s - "$OUT" || { echo "ERROR: $OUT is out of date; run scripts/update-crates.sh" >&2; exit 1; }
    echo "crate list matches Cargo.lock"
else
    list > "$OUT"
    echo "$OUT: $(grep -c crate:// "$OUT") crates"
fi
