# Based on meta-wayland (BSD-2-Clause, https://codeberg.org/flk/meta-wayland)
SUMMARY = "Haptic, LED and sound feedback for application events"
HOMEPAGE = "https://source.puri.sm/Librem5/feedbackd"
LICENSE = "GPL-3.0-only & LGPL-2.1-only"
LIC_FILES_CHKSUM = "file://COPYING;md5=d32239bcb673463ab874e80d47fae504"

SRC_URI = "git://source.puri.sm/Librem5/feedbackd.git;protocol=https;nobranch=1"
SRCREV = "f14642cb0408af9b6bf963eff3bc61eff6b0a1b2"

DEPENDS = "glib-2.0 glib-2.0-native gmobile gsound json-glib libgudev"

inherit gsettings meson pkgconfig

EXTRA_OEMESON = "-Dintrospection=disabled -Dvapi=false -Dtests=false \
                 -Dsystemd_user_unit_dir=${systemd_user_unitdir}"

FILES:${PN} += "${datadir} ${systemd_user_unitdir} ${nonarch_base_libdir}/udev ${nonarch_libdir}/udev"
