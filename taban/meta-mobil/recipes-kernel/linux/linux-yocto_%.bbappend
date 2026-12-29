FILESEXTRAPATHS:prepend := "${THISDIR}/files:"
SRC_URI += "file://mobil-base.cfg"
# Its default, the netfilter feature, is applied after our settings and turns connection tracking
# into modules that the image does not carry. mobil-base.cfg has all the parts that we use.
KERNEL_EXTRA_FEATURES = ""
