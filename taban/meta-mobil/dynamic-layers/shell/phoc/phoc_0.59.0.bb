# Based on meta-wayland (BSD-2-Clause, https://codeberg.org/flk/meta-wayland)
SUMMARY = "Wayland compositor for phones (wlroots)"
HOMEPAGE = "https://gitlab.gnome.org/World/Phosh/phoc"
LICENSE = "GPL-3.0-or-later & MIT & LGPL-2.1-or-later"
LIC_FILES_CHKSUM = "file://LICENSES/GPL-3.0-or-later.txt;md5=d32239bcb673463ab874e80d47fae504"

WLR_DIR = "wlroots-0.20.x"
SRC_URI = "git://gitlab.gnome.org/World/Phosh/phoc.git;protocol=https;nobranch=1;name=phoc \
           git://gitlab.gnome.org/GNOME/gvdb.git;protocol=https;nobranch=1;name=gvdb;subdir=${BB_GIT_DEFAULT_DESTSUFFIX}/subprojects;destsuffix=gvdb \
           git://gitlab.freedesktop.org/wlroots/wlroots.git;protocol=https;nobranch=1;name=wlroots;subdir=${BB_GIT_DEFAULT_DESTSUFFIX}/subprojects;destsuffix=${WLR_DIR}"
SRCREV_phoc = "caebbe49fc18ae34af73e8517ced4313000ab65c"
SRCREV_gvdb = "4758f6fb7f889e074e13df3f914328f3eecb1fd3"
SRCREV_wlroots = "d783533489e1f75d6886c2ab5c5960090ef268f8"
SRCREV_FORMAT = "phoc"

DEPENDS = "glib-2.0 glib-2.0-native gmobile gnome-desktop gsettings-desktop-schemas hwdata-native \
           libdisplay-info libdrm libinput libxkbcommon pixman seatd systemd \
           virtual/egl virtual/libgbm virtual/libgles2 wayland wayland-native wayland-protocols"

inherit features_check gsettings meson pkgconfig

REQUIRED_DISTRO_FEATURES = "wayland opengl"

EXTRA_OEMESON = "-Dembed-wlroots=enabled -Dxwayland=disabled -Dtests=false \
                 -Dwlroots:default_library=static -Dwlroots:xwayland=disabled -Dwlroots:examples=false"

# phoc carries its own wlroots patches; meson would apply them through the wrap file
do_patch[postfuncs] += "patch_wlroots"
patch_wlroots() {
    cd ${S}/subprojects/${WLR_DIR}
    for p in ../packagefiles/wlroots/text-input-v2/*.patch ../packagefiles/wlroots/*.patch; do
        patch -p1 --no-backup-if-mismatch < $p
    done
}

do_install:append() {
    rm -rf ${D}${includedir} ${D}${libdir}/libwlroots* ${D}${libdir}/pkgconfig
    rmdir --ignore-fail-on-non-empty ${D}${libdir} 2>/dev/null || true
}

FILES:${PN} += "${datadir}"
RDEPENDS:${PN} = "xkeyboard-config"
