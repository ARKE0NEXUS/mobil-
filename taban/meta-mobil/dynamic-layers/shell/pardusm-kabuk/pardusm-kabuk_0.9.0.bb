SUMMARY = "Mobile OS native shell (C++/Qt Widgets, no QML)"
LICENSE = "GPL-3.0-or-later"
LIC_FILES_CHKSUM = "file://${COMMON_LICENSE_DIR}/GPL-3.0-or-later;md5=1c76c4cc354acaac30ed4d5eefea7245"

# Built from the sources in this repository
FILESEXTRAPATHS:prepend := "${MOBIL_REPO}/uygulamalar:${THISDIR}/files:"
SRC_URI = "file://pardusm-kabuk file://pardusm-kilit.pam"
S = "${UNPACKDIR}/pardusm-kabuk"

DEPENDS = "qtbase layer-shell-qt libpam wayland wayland-native"

inherit qt6-cmake pkgconfig systemd features_check

REQUIRED_DISTRO_FEATURES = "pam wayland"
SYSTEMD_SERVICE:${PN} = "pardusm-kabuk.service"

do_install:append() {
    install -Dm0755 ${S}/veri/pardusm-kabuk-oturum ${D}${libexecdir}/pardusm-kabuk-oturum
    install -Dm0644 ${S}/veri/pardusm-kabuk.service ${D}${systemd_system_unitdir}/pardusm-kabuk.service
    # Upstream Linux-PAM has no Debian "@include", so the base carries its own policy
    install -Dm0644 ${UNPACKDIR}/pardusm-kilit.pam ${D}${sysconfdir}/pam.d/pardusm-kilit
}

RDEPENDS:${PN} = "phoc mobil-session layer-shell-qt qtbase-plugins glib-2.0-utils dbus-tools \
                   pam-plugin-unix ttf-dejavu-sans"
