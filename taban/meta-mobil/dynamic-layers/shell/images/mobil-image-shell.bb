SUMMARY = "Mobile OS image that boots into the native shell"
LICENSE = "GPL-3.0-or-later"

require recipes-core/images/mobil-image-base.bb

SYSTEMD_DEFAULT_TARGET = "graphical.target"
IMAGE_INSTALL += "pardusm-kabuk mesa-megadriver packagegroup-mobil-connectivity squeekboard mobil-apps"
