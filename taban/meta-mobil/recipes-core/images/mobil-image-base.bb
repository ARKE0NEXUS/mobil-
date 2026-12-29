SUMMARY = "Mobile OS immutable base image (console, no shell UI yet)"
LICENSE = "GPL-3.0-or-later"

inherit core-image

IMAGE_FEATURES += "read-only-rootfs overlayfs-etc"
IMAGE_FSTYPES = "erofs-lz4"
IMAGE_INSTALL = "packagegroup-core-boot mobil-base mobil-firewall"
