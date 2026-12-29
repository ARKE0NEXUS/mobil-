SUMMARY = "Networking, telephony, Bluetooth and audio services of Mobile OS"

inherit packagegroup

RDEPENDS:${PN} = "\
    networkmanager networkmanager-nmcli networkmanager-wifi networkmanager-wwan networkmanager-bluetooth \
    wpa-supplicant wireless-regdb-static dnsmasq \
    modemmanager mobile-broadband-provider-info \
    bluez5 \
    pipewire pipewire-pulse pipewire-spa-plugins-meta pipewire-modules-meta wireplumber alsa-ucm-conf rtkit \
    polkit upower ca-certificates tzdata \
    mobil-settings \
"
