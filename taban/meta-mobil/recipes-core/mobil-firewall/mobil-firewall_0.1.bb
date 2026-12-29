SUMMARY = "Default-drop nftables firewall for Mobile OS"
LICENSE = "GPL-3.0-or-later"
LIC_FILES_CHKSUM = "file://${COMMON_LICENSE_DIR}/GPL-3.0-or-later;md5=1c76c4cc354acaac30ed4d5eefea7245"

# Shares its rules with paketler/pardusm-guvenlik
FILESEXTRAPATHS:prepend := "${MOBIL_REPO}/paketler/pardusm-guvenlik:"
SRC_URI = "file://etc/pardusm/guvenlik-duvari.nft \
           file://usr/lib/systemd/system/pardusm-guvenlik-duvari.service"
S = "${UNPACKDIR}"

inherit allarch systemd

SYSTEMD_SERVICE:${PN} = "pardusm-guvenlik-duvari.service"

do_install() {
    install -Dm0644 ${S}/etc/pardusm/guvenlik-duvari.nft ${D}${sysconfdir}/pardusm/guvenlik-duvari.nft
    install -Dm0644 ${S}/usr/lib/systemd/system/pardusm-guvenlik-duvari.service \
        ${D}${systemd_system_unitdir}/pardusm-guvenlik-duvari.service
}

RDEPENDS:${PN} = "nftables"
