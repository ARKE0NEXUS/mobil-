#!/bin/bash
# Debian packaging tests for paketler/* (builds without modifying repo and
# verifies metadata, permissions, systemd units, nftables, Flatpak, and health gate).
# Usage: ./tests/package-test.sh
set -uo pipefail
ROOT_DIR="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

PASS=0; FAIL=0
assert_ok() {
    local label="$1"; shift
    if "$@"; then
        PASS=$((PASS + 1))
    else
        printf '  [FAIL] %s\n' "$label"
        FAIL=$((FAIL + 1))
    fi
}

echo "== Dependencies and Debian package build"
if bash "$ROOT_DIR/scripts/build-packages.sh" --deb-dir "$TMP/deb" >"$TMP/build.log" 2>&1; then
    assert_ok "build-packages --deb-dir succeeded" true
else
    assert_ok "build-packages --deb-dir succeeded" false
    cat "$TMP/build.log"
fi

PKG_COUNT=$(find "$ROOT_DIR/paketler" -mindepth 2 -maxdepth 3 -path '*/DEBIAN/control' | wc -l)
assert_ok "one .deb per package ($PKG_COUNT)" [ "$(ls "$TMP"/deb/*.deb 2>/dev/null | wc -l)" -eq "$PKG_COUNT" ]

for deb in "$TMP"/deb/*.deb; do
    name=$(dpkg-deb -f "$deb" Package)
    echo "== $name $(dpkg-deb -f "$deb" Version)"
    EX="$TMP/ex/$name"
    mkdir -p "$EX"
    dpkg-deb -R "$deb" "$EX"
    LIST=$(dpkg-deb -c "$deb")

    assert_ok "$name: files owned root:root" bash -c '! grep -vq " root/root " <<< "$1"' _ "$LIST"
    assert_ok "$name: no world-writable files" bash -c '! awk "{print \$1}" <<< "$1" | grep -q "^.\{8\}w"' _ "$LIST"
    assert_ok "$name: Maintainer/Description present" bash -c '[ -n "$(dpkg-deb -f "$1" Maintainer)" ] && [ -n "$(dpkg-deb -f "$1" Description)" ]' _ "$deb"
    assert_ok "$name: Architecture all" [ "$(dpkg-deb -f "$deb" Architecture)" = "all" ]
    assert_ok "$name: DEP-5 GPL-3.0-or-later copyright" bash -c 'grep -q "^Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/" "$1" && grep -q "^License: GPL-3.0-or-later" "$1"' _ "$EX/usr/share/doc/$name/copyright"
    assert_ok "$name: changelog.gz matches Version" bash -c 'zcat "$1" | head -1 | grep -qF "$2 ($3) "' _ "$EX/usr/share/doc/$name/changelog.gz" "$name" "$(dpkg-deb -f "$deb" Version)"
    if command -v dpkg-parsechangelog >/dev/null; then
        assert_ok "$name: changelog parses cleanly" bash -c 'zcat "$1" > "$2" && dpkg-parsechangelog -l "$2" >/dev/null' _ "$EX/usr/share/doc/$name/changelog.gz" "$TMP/cl-$name"
    fi

    for maint in preinst postinst prerm postrm; do
        [ -f "$EX/DEBIAN/$maint" ] || continue
        assert_ok "$name: $maint executable" [ -x "$EX/DEBIAN/$maint" ]
        assert_ok "$name: $maint sh syntax" sh -n "$EX/DEBIAN/$maint"
        assert_ok "$name: $maint has set -e" grep -q '^set -e' "$EX/DEBIAN/$maint"
    done

    if [ -f "$EX/DEBIAN/conffiles" ]; then
        while read -r cf; do
            [ -n "$cf" ] && assert_ok "$name: conffile exists: $cf" [ -f "$EX$cf" ]
        done < "$EX/DEBIAN/conffiles"
    fi
    while read -r f; do
        assert_ok "$name: /etc file listed in conffiles: ${f#"$EX"}" grep -qx "${f#"$EX"}" "$EX/DEBIAN/conffiles" 2>/dev/null
    done < <(find "$EX/etc" -type f 2>/dev/null)

    while read -r f; do
        assert_ok "$name: executable: ${f#"$EX"}" [ -x "$f" ]
        case "$(head -c 20 "$f")" in
            '#!/bin/sh'*) assert_ok "$name: sh syntax: ${f#"$EX"}" sh -n "$f" ;;
            '#!/bin/bash'*) assert_ok "$name: bash syntax: ${f#"$EX"}" bash -n "$f" ;;
            '#!/usr/bin/python3'*) assert_ok "$name: python syntax: ${f#"$EX"}" \
                python3 -c 'import ast, sys; ast.parse(open(sys.argv[1]).read())' "$f" ;;
        esac
    done < <(find "$EX/usr/bin" "$EX/usr/sbin" "$EX/usr/lib/pardusm" "$EX/etc/kernel" "$EX/etc/initramfs" -type f 2>/dev/null)

    while read -r f; do
        case "$f" in
            *.service) assert_ok "$name: [Unit]/[Service] in ${f##*/}" bash -c 'grep -q "^\[Unit\]" "$1" && grep -q "^\[Service\]" "$1"' _ "$f" ;;
            *.path) assert_ok "$name: [Unit]/[Path] in ${f##*/}" bash -c 'grep -q "^\[Unit\]" "$1" && grep -q "^\[Path\]" "$1"' _ "$f" ;;
            *.timer) assert_ok "$name: [Unit]/[Timer] in ${f##*/}" bash -c 'grep -q "^\[Unit\]" "$1" && grep -q "^\[Timer\]" "$1"' _ "$f" ;;
        esac
        if grep -q '^\[Install\]' "$f"; then
            assert_ok "$name: ${f##*/} handled in postinst" grep -q "${f##*/}" "$EX/DEBIAN/postinst"
        fi
        exec_bin=$(sed -n 's/^ExecStart=//p' "$f" | awk '{print $1}')
        case "$exec_bin" in
            /usr/lib/pardusm/*|/usr/sbin/pardusm*) assert_ok "$name: ExecStart shipped: $exec_bin" [ -x "$EX$exec_bin" ] ;;
        esac
    done < <(find "$EX/usr/lib/systemd/system" -maxdepth 1 \( -name '*.service' -o -name '*.path' -o -name '*.timer' \) 2>/dev/null)

    if [ "$name" = pardusm-cihaz-sdm845 ]; then
        assert_ok "$name: early qbootctl confirm disabled" grep -q '^ConditionPathExists=/nonexistent$' "$EX/usr/lib/systemd/system/qbootctl.service.d/pardusm.conf"
        assert_ok "$name: acilis-onayla requires A/B slot_suffix" grep -q '^ConditionKernelCommandLine=androidboot\.slot_suffix$' "$EX/usr/lib/systemd/system/pardusm-acilis-onayla.service"
        assert_ok "$name: acilis-onayla waits for pardusm-guvenlik-duvari" grep -q 'After=.*pardusm-guvenlik-duvari\.service' "$EX/usr/lib/systemd/system/pardusm-acilis-onayla.service"
    fi
    if [ "$name" = pardusm-ayarlar ]; then
        assert_ok "$name: geoclue BeaconDB URL configured" grep -q '^url=https://api\.beacondb\.net/v1/geolocate$' "$EX/etc/geoclue/conf.d/90-pardusm.conf"
        assert_ok "$name: zram zstd base config present without device conflict" grep -q '^compression-algorithm = zstd$' "$EX/usr/lib/systemd/zram-generator.conf.d/20-pardusm-base.conf"
        assert_ok "$name: systemd-oomd mobile policy present" grep -q '^SwapUsedLimit=85%$' "$EX/usr/lib/systemd/oomd.conf.d/50-pardusm-mobile.conf"
        assert_ok "$name: TR regdomain modprobe rule present" grep -q '^options cfg80211 ieee80211_regdom=TR$' "$EX/etc/modprobe.d/pardusm-wifi-tr.conf"
        assert_ok "$name: tr-apn.json valid JSON" python3 -m json.tool "$EX/etc/pardusm/tr-apn.json" >/dev/null
    fi
    if [ "$name" = pardusm-uygulamalar ]; then
        repo_cfg="$EX/usr/share/pardusm/flathub.flatpakrepo"
        assert_ok "$name: flathub Url= valid" grep -qx 'Url=https://dl\.flathub\.org/repo/' "$repo_cfg"
        assert_ok "$name: flathub Description= valid" grep -qx 'Description=Central repository of Flatpak applications' "$repo_cfg"
        assert_ok "$name: postinst configures flathub" grep -q 'flatpak remote-add' "$EX/DEBIAN/postinst"
    fi

    while read -r f; do
        if command -v desktop-file-validate >/dev/null; then
            assert_ok "$name: desktop-file-validate ${f##*/}" desktop-file-validate "$f"
        fi
        exec_bin=$(sed -n 's/^Exec=//p' "$f" | awk '{print $1}')
        assert_ok "$name: ${f##*/} Exec exists ($exec_bin)" bash -c '[ -x "$1/usr/bin/$2" ] || [ -x "$1/usr/sbin/$2" ]' _ "$EX" "$exec_bin"
    done < <(find "$EX/usr/share/applications" "$EX/etc/xdg/autostart" -name '*.desktop' 2>/dev/null)

    while read -r f; do
        assert_ok "$name: gschema header format" bash -c '! grep -E "^\[" "$1" | grep -vqE "^\[[a-z0-9.-]+\]$"' _ "$f"
    done < <(find "$EX/usr/share/glib-2.0/schemas" -name '*.gschema.override' 2>/dev/null)

    if [ "$name" = pardusm-archive-keyring ]; then
        assert_ok "$name: valid OpenPGP key" bash -c 'gpg --batch --show-keys "$1" 2>/dev/null | grep -q "^pub"' _ "$EX/usr/share/keyrings/pardusm-depo.gpg"
    fi

    while read -r f; do
        assert_ok "$name: apt.conf syntax: ${f##*/}" apt-config -c "$f" dump >/dev/null
    done < <(find "$EX/etc/apt/apt.conf.d" -type f 2>/dev/null)

    while read -r f; do
        if command -v nft >/dev/null && sudo -n true 2>/dev/null; then
            assert_ok "$name: nft -c ${f##*/}" sudo -n nft -c -f "$f"
        fi
        assert_ok "$name: ${f##*/} input default drop" grep -q 'hook input priority filter; policy drop;' "$f"
        assert_ok "$name: ${f##*/} forward default drop" grep -q 'hook forward priority filter; policy drop;' "$f"
        assert_ok "$name: ${f##*/} allows USB DHCP/DNS" grep -q 'iifname "usb0" ip saddr 172.16.42.0/24 ip daddr 172.16.42.1 udp dport { 53, 67 } accept' "$f"
    done < <(find "$EX" -name '*.nft' 2>/dev/null)

    while read -r f; do
        assert_ok "$name: ${f##*/} mode 0600" [ "$(stat -c %a "$f")" = "600" ]
    done < <(find "$EX" -name '*.nmconnection' 2>/dev/null)
done

echo "== pardusm-tani --health regression tests"
mkdir -p "$TMP/health-bin" "$TMP/health-pass" "$TMP/health-fail"
cat > "$TMP/health-bin/systemctl" <<'SC'
#!/bin/sh
if [ "$1" = "list-units" ]; then exit 0; fi
if [ "$1" = "is-active" ]; then
    case "$2" in
        pardusm-kabuk.service|NetworkManager.service) echo "active"; exit 0 ;;
        phosh.service) echo "inactive"; exit 3 ;;
        pardusm-guvenlik-duvari.service)
            if [ "${MOCK_FW:-1}" = 1 ]; then echo "active"; exit 0; fi
            echo "inactive"; exit 3 ;;
        nftables.service)
            # Always inactive when pardusm-guvenlik-duvari.service owns nftables
            echo "inactive"; exit 3 ;;
    esac
fi
echo "unknown"
exit 3
SC
chmod +x "$TMP/health-bin/systemctl"

assert_ok "pardusm-tani --health passes with pardusm-guvenlik active and nftables inactive" \
    bash -c 'out=$(PATH="$1:$PATH" MOCK_FW=1 sh "$2" --health); grep -qx "PARDUSM-HEALTH PASS" <<< "$out"' \
    _ "$TMP/health-bin" "$ROOT_DIR/paketler/pardusm-tani/usr/bin/pardusm-tani"

assert_ok "pardusm-tani --health fails with firewall_inactive when both firewall units inactive" \
    bash -c 'out=$(PATH="$1:$PATH" MOCK_FW=0 sh "$2" --health); [ $? -eq 1 ] && grep -q "firewall_inactive" <<< "$out"' \
    _ "$TMP/health-bin" "$ROOT_DIR/paketler/pardusm-tani/usr/bin/pardusm-tani"

echo "== Mainline OS subsystem regression tests"
APN_DB="$ROOT_DIR/paketler/pardusm-ayarlar/etc/pardusm/tr-apn.json"
APN_BIN="$ROOT_DIR/paketler/pardusm-ayarlar/usr/sbin/pardusm-apn"
assert_ok "tr-apn lookup resolves Turkcell (28601) MMS settings" \
    bash -c 'out=$(PARDUSM_APN_DB="$1" sh "$2" --lookup 28601); grep -q "^carrier=Turkcell$" <<< "$out" && grep -q "^mmsc=http://mms.turkcell.com.tr/servlets/mms$" <<< "$out"' \
    _ "$APN_DB" "$APN_BIN"
assert_ok "tr-apn lookup resolves Vodafone TR (28602) and Turk Telekom (28603)" \
    bash -c 'PARDUSM_APN_DB="$1" sh "$2" --lookup 28602 | grep -q "^mms_proxy=217.31.233.18:9401$" && PARDUSM_APN_DB="$1" sh "$2" --lookup 28603 | grep -q "^carrier=Turk Telekom$"' \
    _ "$APN_DB" "$APN_BIN"
assert_ok "tr-apn rejects unknown MCC/MNC" \
    bash -c '! PARDUSM_APN_DB="$1" sh "$2" --lookup 99999 >/dev/null 2>&1' \
    _ "$APN_DB" "$APN_BIN"

mkdir -p "$TMP/syspower" "$TMP/cpufreq/policy0" "$TMP/ps/bat0" "$TMP/wakeup/w0"
printf 'deep [s2idle]\n' > "$TMP/syspower/mem_sleep"
printf 'performance balance_performance balance_power power\n' > "$TMP/cpufreq/policy0/energy_performance_available_preferences"
printf 'balance_performance\n' > "$TMP/cpufreq/policy0/energy_performance_preference"
printf '4\n' > "$TMP/ps/bat0/capacity"
GUC_BIN="$ROOT_DIR/paketler/pardusm-ayarlar/usr/sbin/pardusm-guc"
assert_ok "pardusm-guc applies powersave EPP and s2idle" \
    bash -c 'PARDUSM_POWER_DIR="$1" PARDUSM_CPUFREQ_DIR="$2" sh "$3" --profile powersave && [ "$(cat "$2/policy0/energy_performance_preference")" = "power" ]' \
    _ "$TMP/syspower" "$TMP/cpufreq" "$GUC_BIN"
assert_ok "pardusm-guc --status reports CRITICAL below 5% battery" \
    bash -c 'PARDUSM_POWER_DIR="$1" PARDUSM_CPUFREQ_DIR="$2" PARDUSM_POWER_SYSFS="$3" PARDUSM_WAKEUP_DIR="$4" sh "$5" --status | grep -q "battery=4% (CRITICAL)"' \
    _ "$TMP/syspower" "$TMP/cpufreq" "$TMP/ps" "$TMP/wakeup" "$GUC_BIN"

mkdir -p "$TMP/usbdev/1-1" "$TMP/usbdev/usb1"
printf '08\n' > "$TMP/usbdev/1-1/bDeviceClass"
printf '1\n' > "$TMP/usbdev/1-1/authorized"
printf '09\n' > "$TMP/usbdev/usb1/bDeviceClass"
printf '1\n' > "$TMP/usbdev/usb1/authorized"
USBLOCK_BIN="$ROOT_DIR/paketler/pardusm-guvenlik/usr/lib/pardusm/usb-lock"
assert_ok "usb-lock blocks new USB data device when screen locked" \
    bash -c 'export PARDUSM_USB_BLOCKED="$2/../usb-blocked"; PARDUSM_USB_LOCKED=1 sh "$1" enforce "$2/1-1" && [ "$(cat "$2/1-1/authorized")" = "0" ]' \
    _ "$USBLOCK_BIN" "$TMP/usbdev"
assert_ok "usb-lock keeps USB root hubs authorized even when locked" \
    bash -c 'export PARDUSM_USB_BLOCKED="$2/../usb-blocked"; PARDUSM_USB_LOCKED=1 sh "$1" enforce "$2/usb1" && [ "$(cat "$2/usb1/authorized")" = "1" ]' \
    _ "$USBLOCK_BIN" "$TMP/usbdev"

# usb-lock: a blocked device must come back after unlock, built-in devices are never blocked
usblock() { env PARDUSM_USB_BLOCKED="$TMP/usb-blocked" PARDUSM_USB_LOCKED="$1" sh "$USBLOCK_BIN" "${@:2}"; }
printf '1\n' > "$TMP/usbdev/1-1/authorized"; rm -f "$TMP/usb-blocked"
usblock 0 enforce "$TMP/usbdev/1-1"
assert_ok "usb-lock leaves new devices alone while unlocked" [ "$(cat "$TMP/usbdev/1-1/authorized")" = 1 ]
usblock 1 enforce "$TMP/usbdev/1-1"
blocked=$(cat "$TMP/usbdev/1-1/authorized")
usblock 0 release
assert_ok "usb-lock reauthorizes blocked devices after unlock" [ "$blocked$(cat "$TMP/usbdev/1-1/authorized")" = 01 ]
printf 'fixed\n' > "$TMP/usbdev/1-1/removable"
usblock 1 enforce "$TMP/usbdev/1-1"
assert_ok "usb-lock never blocks built-in (fixed) devices" [ "$(cat "$TMP/usbdev/1-1/authorized")" = 1 ]

mkdir -p "$TMP/pstore" "$TMP/bg-bin"
printf 'Oops! kernel panic\n' > "$TMP/pstore/dmesg-ramoops-0"
printf 'root=LABEL=pardusm-root androidboot.slot_suffix=_a\n' > "$TMP/bg-cmdline"
printf '#!/bin/sh\necho "$*" >> "%s"\n' "$TMP/qboot-slot.log" > "$TMP/bg-bin/qbootctl"
printf '#!/bin/sh\nexit 0\n' > "$TMP/bg-bin/health-ok"
printf '#!/bin/sh\nexit 1\n' > "$TMP/bg-bin/health-bad"
chmod +x "$TMP/bg-bin"/*
BG_BIN="$ROOT_DIR/paketler/pardusm-guvenlik/usr/sbin/pardusm-boot-guard"
bootguard() {  # <health-ok|health-bad> <option>
    env PATH="$TMP/bg-bin:$PATH" PARDUSM_BOOT_STATE_DIR="$TMP/bg-state" PARDUSM_CRASH_DIR="$TMP/bg-crash" \
        PARDUSM_PSTORE_DIR="$TMP/pstore" PARDUSM_CMDLINE="$TMP/bg-cmdline" \
        PARDUSM_HEALTH_CMD="$TMP/bg-bin/$1" sh "$BG_BIN" "$2" >/dev/null 2>&1
}
bg_reset() { rm -rf "$TMP/bg-state" "$TMP/bg-crash" "$TMP/qboot-slot.log"; }

bg_reset; mkdir -p "$TMP/bg-state"; touch "$TMP/bg-state/healthy_b"
for _ in 1 2 3 4 5 6; do bootguard health-ok --record-boot; bootguard health-ok --confirm; done
assert_ok "boot-guard: healthy boots never switch the slot" [ ! -e "$TMP/qboot-slot.log" ]
assert_ok "boot-guard: --confirm resets the counter" [ "$(cat "$TMP/bg-state/fail_count")" = 0 ]
assert_ok "boot-guard: a persistent pstore record is archived once" \
    [ "$(find "$TMP/bg-crash" -name '*dmesg-ramoops-0' | wc -l)" -eq 1 ]
for _ in 1 2 3; do bootguard health-bad --record-boot; bootguard health-bad --confirm; done
assert_ok "boot-guard: no rollback before 3 boots have failed" [ ! -e "$TMP/qboot-slot.log" ]
bootguard health-bad --record-boot
assert_ok "boot-guard: rolls back to the confirmed slot after 3 failed boots" \
    [ "$(cat "$TMP/qboot-slot.log" 2>/dev/null)" = "-s b" ]
bootguard health-ok --confirm
assert_ok "boot-guard: a scheduled rollback is not confirmed away" \
    grep -q '^rollback_triggered' "$TMP/bg-state/last_status"
printf 'androidboot.slot_suffix=_b\n' > "$TMP/bg-cmdline"
for _ in 1 2 3 4 5; do bootguard health-bad --record-boot; done
assert_ok "boot-guard: never bounces back to the failed slot" [ "$(wc -l < "$TMP/qboot-slot.log")" -eq 1 ]

bg_reset
for _ in 1 2 3 4 5; do bootguard health-bad --record-boot; done
assert_ok "boot-guard: never switches to a slot that was not confirmed healthy" \
    bash -c '[ ! -e "$1" ] && grep -q "^recovery_recommended" "$2"' _ "$TMP/qboot-slot.log" "$TMP/bg-state/last_status"
assert_ok "boot-guard: confirmation is wired to an enabled timer" bash -c \
    'grep -q -- "--confirm" "$1/usr/lib/systemd/system/pardusm-boot-healthy.service" && grep -q "pardusm-boot-healthy\.timer" "$1/DEBIAN/postinst"' \
    _ "$ROOT_DIR/paketler/pardusm-guvenlik"

mkdir -p "$TMP/dri" "$TMP/procfs"
printf 'nodev\tbinder\n' > "$TMP/procfs/filesystems"
printf '65536\n' > "$TMP/procfs/max_user_namespaces"
touch "$TMP/dri/renderD128"
ANDROID_BIN="$ROOT_DIR/paketler/pardusm-ayarlar/usr/sbin/pardusm-android-uyum"
assert_ok "pardusm-android-uyum detects mainline binderfs + Mesa render node" \
    bash -c 'PARDUSM_PROC_FILESYSTEMS="$1" PARDUSM_USER_NS="$2" PARDUSM_DRI_DIR="$3" sh "$4" --check | grep -q "CONFIG_ANDROID_BINDERFS available"' \
    _ "$TMP/procfs/filesystems" "$TMP/procfs/max_user_namespaces" "$TMP/dri" "$ANDROID_BIN"
assert_ok "pardusm-android-uyum returns nonzero when kernel lacks binderfs" \
    bash -c '! PARDUSM_PROC_FILESYSTEMS=/dev/null PARDUSM_USER_NS="$1" PARDUSM_DRI_DIR="$2" PARDUSM_BINDER_DIR=/nonexistent sh "$3" --check >/dev/null' \
    _ "$TMP/procfs/max_user_namespaces" "$TMP/dri" "$ANDROID_BIN"
mkdir -p "$TMP/tani-bin"
ln -sf "$ANDROID_BIN" "$TMP/tani-bin/pardusm-android-uyum"
assert_ok "pardusm-tani --android delegates to mainline binderfs probe" \
    bash -c 'PATH="$1:$PATH" PARDUSM_PROC_FILESYSTEMS="$2" PARDUSM_USER_NS="$3" PARDUSM_DRI_DIR="$4" sh "$5" --android | grep -q "CONFIG_ANDROID_BINDERFS available"' \
    _ "$TMP/tani-bin" "$TMP/procfs/filesystems" "$TMP/procfs/max_user_namespaces" "$TMP/dri" "$ROOT_DIR/paketler/pardusm-tani/usr/bin/pardusm-tani"

echo "RESULT: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
