# Wayland Protocols

Protocol definitions not packaged in Debian/Pardus 25 (client C stubs are
generated at build time using `wayland-scanner`).

| File | Source | License |
|---|---|---|
| `wlr-foreign-toplevel-management-unstable-v1.xml` | [wlr-protocols](https://gitlab.freedesktop.org/wlroots/wlr-protocols/-/blob/master/unstable/wlr-foreign-toplevel-management-unstable-v1.xml) (2026-12-15, sha256 `a5a03078…e6de15`) | Permission notice at top of XML (HPND-style) |
| `wlr-output-power-management-unstable-v1.xml` | [wlr-protocols](https://gitlab.freedesktop.org/wlroots/wlr-protocols/-/blob/master/unstable/wlr-output-power-management-unstable-v1.xml) (2026-12-30, sha256 `7ebd98f3…b20de`) | MIT, notice at top of XML |
| `ext-idle-notify-v1.xml` | [wayland-protocols](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/staging/ext-idle-notify/ext-idle-notify-v1.xml) (2026-12-30, sha256 `e56a9c22…f4c30`) | MIT, notice at top of XML |

The navigation bar, home screen, and recent apps view use this protocol to
track open windows, minimize them, bring them to the foreground, and close them.
The lock screen uses the other two to dim the screen, turn it off and lock the
phone when nobody touches it. `phoc` exposes all three; our own future compositor will expose them as well.
