SUMMARY = "Device policy of Mobile OS: carriers, power, charging, USB lock, hardening"
LICENSE = "GPL-3.0-or-later"
LIC_FILES_CHKSUM = "file://${COMMON_LICENSE_DIR}/GPL-3.0-or-later;md5=1c76c4cc354acaac30ed4d5eefea7245"

# files/ mirrors the target file system
SRC_URI = "file://etc file://usr file://90_mobil.gschema.override"
S = "${UNPACKDIR}"

inherit allarch gsettings systemd

SYSTEMD_SERVICE:${PN} = "mobil-power.service mobil-charge-guard.service"

do_install() {
    for f in $(cd ${S} && find etc usr -type f); do
        case $f in
            usr/sbin/*|usr/lib/mobil/*) mode=0755 ;;
            *) mode=0644 ;;
        esac
        install -Dm$mode ${S}/$f ${D}/$f
    done
    install -Dm0644 ${S}/90_mobil.gschema.override ${D}${datadir}/glib-2.0/schemas/90_mobil.gschema.override
}

FILES:${PN} += "${nonarch_libdir} ${datadir}"
RDEPENDS:${PN} = "gsettings-desktop-schemas"
