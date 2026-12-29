# Based on meta-wayland (BSD-2-Clause, https://codeberg.org/flk/meta-wayland)
SUMMARY = "Helpers for GNOME on mobile devices (display cutouts), needed by phoc"
HOMEPAGE = "https://gitlab.gnome.org/World/Phosh/gmobile"
LICENSE = "GPL-3.0-only & LGPL-2.1-only"
LIC_FILES_CHKSUM = "file://COPYING;md5=d32239bcb673463ab874e80d47fae504"

SRC_URI = "git://gitlab.gnome.org/World/Phosh/gmobile.git;protocol=https;nobranch=1"
SRCREV = "ee063f756afe51498801863412762a525fa552e0"

DEPENDS = "glib-2.0 json-glib"

inherit meson pkgconfig

EXTRA_OEMESON = "-Dexamples=false -Dtests=false -Dintrospection=false -Dvapi=false"

do_install:append() {
    # Included by the public headers but not installed upstream
    [ -e ${D}${includedir}/gm-config.h ] || install -m 0644 ${B}/gm-config.h ${D}${includedir}/
}

FILES:${PN} += "${nonarch_base_libdir}/udev ${nonarch_libdir}/udev ${datadir}"
