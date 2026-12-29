# Based on meta-wayland (BSD-2-Clause, https://codeberg.org/flk/meta-wayland)
SUMMARY = "On-screen keyboard for Wayland (Turkish Q and F layouts included)"
HOMEPAGE = "https://gitlab.gnome.org/World/Phosh/squeekboard"
LICENSE = "GPL-3.0-only & GPL-3.0-or-later"
LIC_FILES_CHKSUM = "file://COPYING;md5=1ebbd3e34237af26da5dc08a4e440464 \
                    file://debian/copyright;md5=4dbf2d985c407c84a6622b9c95f23802"

require squeekboard-crates.inc

SRC_URI += "git://gitlab.gnome.org/World/Phosh/squeekboard.git;protocol=https;nobranch=1 \
            file://0001-pass-additional-arguments-to-cargo.patch"
SRCREV = "15569da021824b6da5c337ba9875c5002158f43e"

DEPENDS = "feedbackd glib-2.0 glib-2.0-native gnome-desktop gtk+3 libbsd libxkbcommon \
           wayland wayland-native wayland-protocols"

inherit cargo meson rust pkgconfig cargo-update-recipe-crates gsettings gettext

EXTRA_OEMESON = "-Dcargo-flags=[\'--target\',\'${RUST_HOST_SYS}\',\'-v\'] \
                 -Dtests=false -Dstrict=false -Ddepdatadir=${datadir}"

export CARGO_FEATURE_STD = "1"

do_configure() {
    cargo_common_do_configure
    meson_do_configure
}

do_compile() {
    oe_cargo_fix_env
    export RUSTFLAGS="${RUSTFLAGS}"
    export RUST_TARGET_PATH="${RUST_TARGET_PATH}"
    meson_do_compile
}

do_install() {
    oe_cargo_fix_env
    export RUSTFLAGS="${RUSTFLAGS}"
    export RUST_TARGET_PATH="${RUST_TARGET_PATH}"
    meson_do_install
}

FILES:${PN} += "${datadir}"
RDEPENDS:${PN} = "feedbackd gsettings-desktop-schemas"
