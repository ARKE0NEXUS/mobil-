SUMMARY = "Device policy shared with the packages in paketler/: carriers, power, hardening"
LICENSE = "GPL-3.0-or-later"
LIC_FILES_CHKSUM = "file://${COMMON_LICENSE_DIR}/GPL-3.0-or-later;md5=1c76c4cc354acaac30ed4d5eefea7245"

FILESEXTRAPATHS:prepend := "${THISDIR}/files:${MOBIL_REPO}/paketler/pardusm-ayarlar:${MOBIL_REPO}/paketler/pardusm-guvenlik:${MOBIL_REPO}/paketler/pardusm-tani:"

# Installed at the same path they have in the source package
MOBIL_FILES = "\
    etc/modprobe.d/pardusm-wifi-tr.conf \
    etc/pardusm/charge.conf \
    etc/pardusm/power.conf \
    etc/pardusm/tr-apn.json \
    etc/sysctl.d/90-pardusm-guvenlik.conf \
    etc/udev/rules.d/70-pardusm-usb-lock.rules \
    etc/wireplumber/wireplumber.conf.d/50-pardusm-mobile.conf \
    usr/lib/sysctl.d/50-pardusm-mobile-mm.conf \
    usr/lib/systemd/system/pardusm-charge-guard.service \
    usr/lib/systemd/system/pardusm-guc.service \
    usr/lib/systemd/system/pardusm-usb-release.service \
    usr/lib/udev/rules.d/60-pardusm-guc-tusu.rules \
"
MOBIL_PROGRAMS = "\
    usr/bin/pardusm-tani \
    usr/lib/pardusm/usb-lock \
    usr/sbin/pardusm-apn \
    usr/sbin/pardusm-charge-guard \
    usr/sbin/pardusm-guc \
"
SRC_URI = "${@' '.join('file://' + f for f in (d.getVar('MOBIL_FILES') + d.getVar('MOBIL_PROGRAMS')).split())}"
SRC_URI += "file://90_mobil.gschema.override"
S = "${UNPACKDIR}"

inherit allarch gsettings systemd

SYSTEMD_SERVICE:${PN} = "pardusm-guc.service pardusm-charge-guard.service"

do_install() {
    for f in ${MOBIL_FILES}; do install -Dm0644 ${S}/$f ${D}/$f; done
    for f in ${MOBIL_PROGRAMS}; do install -Dm0755 ${S}/$f ${D}/$f; done
    install -Dm0644 ${S}/90_mobil.gschema.override ${D}${datadir}/glib-2.0/schemas/90_mobil.gschema.override
}

FILES:${PN} += "${nonarch_libdir} ${datadir}/glib-2.0"
RDEPENDS:${PN} = "gsettings-desktop-schemas"
