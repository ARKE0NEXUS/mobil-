SUMMARY = "Mobile OS apps and services: System Center, phone, messages, settings, telephony (Rust, Slint)"
LICENSE = "GPL-3.0-only"
LIC_FILES_CHKSUM = "file://${COMMON_LICENSE_DIR}/GPL-3.0-or-later;md5=1c76c4cc354acaac30ed4d5eefea7245"

# Built from the sources in this repository
FILESEXTRAPATHS:prepend := "${MOBIL_REPO}/uygulamalar:"
SRC_URI = "file://mobil"
S = "${UNPACKDIR}/mobil"
require mobil-apps-crates.inc

DEPENDS = "fontconfig libxkbcommon wayland virtual/egl virtual/libgles2"

inherit cargo pkgconfig systemd features_check

REQUIRED_DISTRO_FEATURES = "wayland opengl systemd"
MOBIL_ID = "io.github.arke0nexus.mobil"
SYSTEMD_SERVICE:${PN} = "mobil-settingsd.service"
# Started by D-Bus on the first request
SYSTEMD_AUTO_ENABLE = "disable"

do_install() {
    bin=${B}/target/${CARGO_TARGET_SUBDIR}
    install -Dm0755 $bin/mobil-center ${D}${bindir}/mobil-center
    install -Dm0755 $bin/mobil-settingsd ${D}${libexecdir}/mobil-settingsd
    install -Dm0755 $bin/mobil-phone ${D}${bindir}/mobil-phone
    install -Dm0755 $bin/mobil-telephonyd ${D}${libexecdir}/mobil-telephonyd
    install -Dm0644 ${S}/telephonyd/data/50-mobil-telephony.rules ${D}${datadir}/polkit-1/rules.d/50-mobil-telephony.rules
    install -Dm0644 ${S}/settingsd/data/mobil-settingsd.service ${D}${systemd_system_unitdir}/mobil-settingsd.service
    install -Dm0644 ${S}/settingsd/data/${MOBIL_ID}.Settings.conf ${D}${datadir}/dbus-1/system.d/${MOBIL_ID}.Settings.conf
    install -Dm0644 ${S}/settingsd/data/${MOBIL_ID}.Settings.service ${D}${datadir}/dbus-1/system-services/${MOBIL_ID}.Settings.service
    for app in Center Welcome; do
        install -Dm0644 ${S}/center/data/${MOBIL_ID}.$app.desktop ${D}${datadir}/applications/${MOBIL_ID}.$app.desktop
    done
    install -Dm0644 ${S}/center/data/${MOBIL_ID}.Center.svg ${D}${datadir}/icons/hicolor/scalable/apps/${MOBIL_ID}.Center.svg
    for app in Phone Messages; do
        install -Dm0644 ${S}/phone/data/${MOBIL_ID}.$app.desktop ${D}${datadir}/applications/${MOBIL_ID}.$app.desktop
        install -Dm0644 ${S}/phone/data/${MOBIL_ID}.$app.svg ${D}${datadir}/icons/hicolor/scalable/apps/${MOBIL_ID}.$app.svg
    done
}

FILES:${PN} += "${datadir}"
# Slint loads these libraries at run time, so they are not found automatically.
# shadow provides chpasswd, pam-plugin-unix provides unix_chkpwd.
RDEPENDS:${PN} = "libxkbcommon wayland fontconfig libegl libgles2 xkeyboard-config ttf-dejavu-sans \
                   ttf-dejavu-sans-mono shadow pam-plugin-unix mobil-base glib-2.0-utils \
                   feedbackd sound-theme-freedesktop"
