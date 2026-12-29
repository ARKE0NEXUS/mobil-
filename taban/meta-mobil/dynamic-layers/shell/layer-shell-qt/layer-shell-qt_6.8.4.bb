SUMMARY = "wlr-layer-shell integration for Qt clients"
HOMEPAGE = "https://invent.kde.org/plasma/layer-shell-qt"
LICENSE = "LGPL-3.0-or-later & BSD-3-Clause & MIT"
LIC_FILES_CHKSUM = "file://LICENSES/LGPL-3.0-or-later.txt;md5=3000208d539ec061b899bce1d9ce9404 \
                    file://LICENSES/BSD-3-Clause.txt;md5=f225922a2c12dfa5218fb70c49db3ea6 \
                    file://LICENSES/MIT.txt;md5=7dda4e90ded66ab88b86f76169f28663"

SRC_URI = "git://invent.kde.org/plasma/layer-shell-qt.git;protocol=https;nobranch=1 \
           file://0001-build-without-qml-and-tests.patch"
SRCREV = "034a61bc3d1dce51906803eeaa8752abff4c297c"

DEPENDS = "qtbase extra-cmake-modules libxkbcommon wayland wayland-native wayland-protocols"

inherit qt6-cmake pkgconfig

EXTRA_OECMAKE += "-DBUILD_TESTING=OFF -DKDE_INSTALL_QTPLUGINDIR=${QT6_INSTALL_PLUGINSDIR}"

FILES:${PN} += "${QT6_INSTALL_PLUGINSDIR}/wayland-shell-integration"
