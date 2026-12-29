SUMMARY = "Mobile OS base layout, early-boot tools and boot self-test"
LICENSE = "GPL-3.0-or-later"
LIC_FILES_CHKSUM = "file://${COMMON_LICENSE_DIR}/GPL-3.0-or-later;md5=1c76c4cc354acaac30ed4d5eefea7245"

SRC_URI = "file://mobil-selftest file://mobil-selftest.service file://mobil-factory-reset"
S = "${UNPACKDIR}"

inherit allarch systemd

SYSTEMD_SERVICE:${PN} = "mobil-selftest.service"

do_install() {
    install -d ${D}/data
    install -Dm0755 ${S}/mobil-selftest ${D}${libexecdir}/mobil-selftest
    install -Dm0755 ${S}/mobil-factory-reset ${D}${sbindir}/mobil-factory-reset
    install -Dm0644 ${S}/mobil-selftest.service ${D}${systemd_system_unitdir}/mobil-selftest.service
}

FILES:${PN} += "/data ${libexecdir}/mobil-selftest"

# preinit needs findfs, a label-aware mount and e2fsck before systemd starts
RDEPENDS:${PN} = "util-linux-findfs util-linux-mount util-linux-umount e2fsprogs-e2fsck"
