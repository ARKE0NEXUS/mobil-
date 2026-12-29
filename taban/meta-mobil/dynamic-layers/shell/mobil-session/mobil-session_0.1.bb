SUMMARY = "Device user, locale and session defaults for Mobile OS"
LICENSE = "GPL-3.0-or-later"
LIC_FILES_CHKSUM = "file://${COMMON_LICENSE_DIR}/GPL-3.0-or-later;md5=1c76c4cc354acaac30ed4d5eefea7245"

SRC_URI = "file://mobil-home.conf file://locale.conf"
S = "${UNPACKDIR}"

inherit useradd

# Factory PIN 147147, the same as config/pardusm.conf; must be changed during setup.
# "input" is left out on purpose: apps must not read raw touch or key events.
USERADD_PACKAGES = "${PN}"
USERADD_PARAM:${PN} = "-u 1000 -U -M -d /home/mobil -s /bin/sh -G video,audio -p '\$6\$mobilkurulum\$ZeqGkTwcKXxgyTGlMHeflp972nGbjwgu0PvKaPvdtXxbR4sxaLe7.VPD6sE88tRlFcuur9qgJp7qQXxl1Z0tq1' mobil"

do_install() {
    # /home lives on the data partition, so the directory is created at boot
    install -Dm0644 ${S}/mobil-home.conf ${D}${nonarch_libdir}/tmpfiles.d/mobil-home.conf
    install -Dm0644 ${S}/locale.conf ${D}${sysconfdir}/locale.conf
    install -Dm0644 ${S}/locale.conf ${D}${sysconfdir}/default/locale
}

FILES:${PN} += "${nonarch_libdir}/tmpfiles.d"
