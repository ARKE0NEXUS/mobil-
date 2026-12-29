SUMMARY = "CMake modules shared by KDE projects (build-time only)"
HOMEPAGE = "https://invent.kde.org/frameworks/extra-cmake-modules"
LICENSE = "BSD-3-Clause"
LIC_FILES_CHKSUM = "file://COPYING-CMAKE-SCRIPTS;md5=54c7042be62e169199200bc6477f04d1"

SRC_URI = "git://invent.kde.org/frameworks/extra-cmake-modules.git;protocol=https;nobranch=1"
SRCREV = "5e732414679bf7c0ce0fc2b6be62b8791d5895db"

inherit cmake

EXTRA_OECMAKE = "-DBUILD_DOC=OFF -DBUILD_TESTING=OFF"

FILES:${PN}-dev += "${datadir}/ECM"
ALLOW_EMPTY:${PN} = "1"
