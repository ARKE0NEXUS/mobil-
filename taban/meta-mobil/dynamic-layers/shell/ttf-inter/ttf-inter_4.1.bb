SUMMARY = "Inter, the typeface of the Mobile OS user interface"
HOMEPAGE = "https://rsms.me/inter/"
SECTION = "fonts"
LICENSE = "OFL-1.1"
LIC_FILES_CHKSUM = "file://LICENSE.txt;md5=082d8cc7db39783f598b7eda8c911f9d"

SRC_URI = "https://github.com/rsms/inter/releases/download/v${PV}/Inter-${PV}.zip;subdir=inter-${PV} \
           file://52-mobil-fonts.conf"
SRC_URI[sha256sum] = "9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e"
S = "${UNPACKDIR}/inter-${PV}"

# Qt asks for "Sans Serif", which becomes sans-serif only in the rule file 49-sansserif.conf,
# so the rule for Inter has a higher number
INHIBIT_DEFAULT_DEPS = "1"

inherit allarch fontcache

do_configure[noexec] = "1"
do_compile[noexec] = "1"

do_install() {
    for weight in Regular Medium SemiBold Bold; do
        install -Dm0644 ${S}/extras/ttf/Inter-$weight.ttf ${D}${datadir}/fonts/truetype/inter/Inter-$weight.ttf
    done
    install -Dm0644 ${UNPACKDIR}/52-mobil-fonts.conf ${D}${sysconfdir}/fonts/conf.d/52-mobil-fonts.conf
}

FILES:${PN} = "${datadir}/fonts ${sysconfdir}/fonts"
# Letters and symbols that Inter lacks
RDEPENDS:${PN} = "ttf-dejavu-sans"
