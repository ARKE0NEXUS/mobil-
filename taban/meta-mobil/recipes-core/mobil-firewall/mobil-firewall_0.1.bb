SUMMARY = "Default-drop nftables firewall for Mobile OS"
LICENSE = "GPL-3.0-or-later"
LIC_FILES_CHKSUM = "file://${COMMON_LICENSE_DIR}/GPL-3.0-or-later;md5=1c76c4cc354acaac30ed4d5eefea7245"

SRC_URI = "file://firewall.nft file://mobil-firewall.service"
S = "${UNPACKDIR}"

inherit allarch systemd

SYSTEMD_SERVICE:${PN} = "mobil-firewall.service"

do_install() {
    install -Dm0644 ${S}/firewall.nft ${D}${sysconfdir}/mobil/firewall.nft
    install -Dm0644 ${S}/mobil-firewall.service ${D}${systemd_system_unitdir}/mobil-firewall.service
}

RDEPENDS:${PN} = "nftables"
