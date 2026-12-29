// Inter-process D-Bus contract for the Mobile OS shell (single source of truth).
//
// The shell runs as 6 separate Wayland client processes that do not share memory; they
// coordinate strictly over these session D-Bus interfaces (preserved for external
// compatibility with scripts, systemd units, and tests):
//
//   Process (mode) | Session D-Bus Service            | Key Methods / Signals
//   ---------------|----------------------------------|--------------------------------------
//   home (default) | io.github.arke0nexus.mobil.Shell        | GoHome(), ReturnToApp()
//   --lock         | io.github.arke0nexus.mobil.Lock        | IsLocked(), LockChanged(bool)
//   --notifications| org.freedesktop.Notifications    | Notify(), CloseNotification()
//                  | io.github.arke0nexus.mobil.Notifications     | OpenDrawer/Close/Toggle(), StateChanged
//   --recents      | io.github.arke0nexus.mobil.Recents          | Open(), Close(), Toggle(), OpenCount()
//   --panel        | (client)                         | Bildirim + NetworkManager + UPower + BlueZ
//   --nav          | (client)                         | Kabuk + Son + wlr-foreign-toplevel
//   mobil-telephonyd (Rust, uygulamalar/mobil) | io.github.arke0nexus.mobil.Telephony | Dial(), Answer(),
//                  | HangUp(), CurrentCall(), CallChanged(state, number, name, incoming, seconds,
//                  | sim), DeclineWith(text), ReadyMessages(), Sims(), NetworkChanged(), UnlockSim(pin, sim),
//                  | ResetSimPin(puk, pin, sim)
//
// System D-Bus services: org.freedesktop.login1, org.freedesktop.NetworkManager,
// org.freedesktop.UPower, org.bluez (Adapter1/Device1/Battery1 + Agent1 exported by
// --notifications at /io/github/arke0nexus/mobil/BluetoothAgent).
#pragma once

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusPendingCall>
#include <QString>

namespace shell::dbus {

// --- Session D-Bus interfaces ---
inline const QString SHELL_SERVICE = QStringLiteral("io.github.arke0nexus.mobil.Shell");
inline const QString SHELL_PATH = QStringLiteral("/io/github/arke0nexus/mobil/Shell");

inline const QString LOCK_SERVICE = QStringLiteral("io.github.arke0nexus.mobil.Lock");
inline const QString LOCK_PATH = QStringLiteral("/io/github/arke0nexus/mobil/Lock");

inline const QString NOTIFY_SERVICE = QStringLiteral("io.github.arke0nexus.mobil.Notifications");
inline const QString NOTIFY_PATH = QStringLiteral("/io/github/arke0nexus/mobil/Notifications");

inline const QString RECENTS_SERVICE = QStringLiteral("io.github.arke0nexus.mobil.Recents");
inline const QString RECENTS_PATH = QStringLiteral("/io/github/arke0nexus/mobil/Recents");

inline const QString FDO_NOTIFY_SERVICE = QStringLiteral("org.freedesktop.Notifications");
inline const QString FDO_NOTIFY_PATH = QStringLiteral("/org/freedesktop/Notifications");

inline const QString TELEPHONY_SERVICE = QStringLiteral("io.github.arke0nexus.mobil.Telephony");
// Notification category for full-screen warnings; only honoured from the telephony service
inline const QString EMERGENCY_CATEGORY = QStringLiteral("x-mobil.emergency");
inline const QString TELEPHONY_PATH = QStringLiteral("/io/github/arke0nexus/mobil/Telephony");

// --- Standard system D-Bus interfaces ---
inline const QString DBUS_PROPERTIES = QStringLiteral("org.freedesktop.DBus.Properties");

inline const QString LOGIN_SERVICE = QStringLiteral("org.freedesktop.login1");
inline const QString LOGIN_PATH = QStringLiteral("/org/freedesktop/login1");
inline const QString LOGIN_MANAGER = QStringLiteral("org.freedesktop.login1.Manager");
inline const QString LOGIN_SESSION = QStringLiteral("org.freedesktop.login1.Session");

inline const QString NM_SERVICE = QStringLiteral("org.freedesktop.NetworkManager");
inline const QString NM_PATH = QStringLiteral("/org/freedesktop/NetworkManager");

inline const QString UPOWER_SERVICE = QStringLiteral("org.freedesktop.UPower");
inline const QString UPOWER_PATH = QStringLiteral("/org/freedesktop/UPower/devices/DisplayDevice");
inline const QString UPOWER_DEVICE = QStringLiteral("org.freedesktop.UPower.Device");

// Sends a fire-and-forget asynchronous method call over the session D-Bus.
inline void call_session_async(const QString &service, const QString &path, const QString &method)
{
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return;
    QDBusMessage msg = QDBusMessage::createMethodCall(service, path, service, method);
    bus.asyncCall(msg);
}

inline void notify_shell(const QString &method)
{
    call_session_async(SHELL_SERVICE, SHELL_PATH, method);
}

inline void notify_recents(const QString &method)
{
    call_session_async(RECENTS_SERVICE, RECENTS_PATH, method);
}

inline void notify_drawer(const QString &method)
{
    call_session_async(NOTIFY_SERVICE, NOTIFY_PATH, method);
}

}  // namespace shell::dbus
