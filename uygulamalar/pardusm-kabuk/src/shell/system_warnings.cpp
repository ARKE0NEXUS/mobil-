#include "shell/system_warnings.h"

#include "common/dbus_contract.h"

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QDateTime>
#include <QDir>
#include <QLocale>
#include <QStorageInfo>

#include <algorithm>

using shell::warn::Level;

namespace {

constexpr double BATTERY_LOW = 15.0;
constexpr double BATTERY_CRITICAL = 5.0;
constexpr double BATTERY_MARGIN = 2.0;
// UPower device states
constexpr uint CHARGING = 1;
constexpr uint FULLY_CHARGED = 4;
constexpr uint PENDING_CHARGE = 5;

constexpr double GIB = 1024.0 * 1024.0 * 1024.0;
constexpr int LOOK_AGAIN_MS = 10 * 60 * 1000;

}  // namespace

SystemWarnings::SystemWarnings(QObject *parent)
    : QObject(parent), battery_(BATTERY_LOW, BATTERY_CRITICAL, BATTERY_MARGIN), storage_(0, 0, 0)
{
    timer_.setTimerType(Qt::VeryCoarseTimer);
    timer_.setInterval(LOOK_AGAIN_MS);
    connect(&timer_, &QTimer::timeout, this, [this] {
        look_at_battery();
        look_at_storage();
    });
}

void SystemWarnings::start()
{
    QDBusConnection::systemBus().connect(shell::dbus::UPOWER_SERVICE, shell::dbus::UPOWER_PATH,
                                         shell::dbus::DBUS_PROPERTIES, QStringLiteral("PropertiesChanged"), this,
                                         SLOT(look_at_battery()));
    look_at_battery();
    look_at_storage();
    timer_.start();
}

void SystemWarnings::look_at_battery()
{
    QDBusConnection bus = QDBusConnection::systemBus();
    if (!bus.isConnected())
        return;
    QDBusMessage query = QDBusMessage::createMethodCall(shell::dbus::UPOWER_SERVICE, shell::dbus::UPOWER_PATH,
                                                        shell::dbus::DBUS_PROPERTIES, QStringLiteral("GetAll"));
    query << shell::dbus::UPOWER_DEVICE;
    auto *watcher = new QDBusPendingCallWatcher(bus.asyncCall(query), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher *w) {
        const QDBusPendingReply<QVariantMap> reply = *w;
        w->deleteLater();
        if (reply.isError())
            return;
        const QVariantMap facts = reply.value();
        battery_changed(facts.value(QStringLiteral("IsPresent")).toBool(),
                        facts.value(QStringLiteral("Percentage")).toDouble(),
                        facts.value(QStringLiteral("State")).toUInt());
    });
}

void SystemWarnings::look_at_storage()
{
    const QStorageInfo home(QDir::homePath());
    if (home.isValid() && home.isReady())
        storage_changed(home.bytesAvailable(), home.bytesTotal());
}

void SystemWarnings::battery_changed(bool present, double percent, uint state)
{
    const bool fine = !present || state == CHARGING || state == FULLY_CHARGED || state == PENDING_CHARGE;
    const Level before = battery_.level();
    if (!battery_.update(percent, fine))
        return;
    const Level now = battery_.level();
    report(Battery, before, now, tr("Battery at %1%").arg(qRound(percent)),
           now == Level::Critical ? tr("The phone will turn off soon. Connect the charger now.")
                                  : tr("Connect the charger soon."));
}

void SystemWarnings::storage_changed(qint64 free_bytes, qint64 total_bytes)
{
    if (total_bytes <= 0)
        return;
    const double low = std::min(static_cast<double>(total_bytes) * 0.05, GIB);
    storage_.set_limits(low, low / 5.0, low / 10.0);
    const Level before = storage_.level();
    if (!storage_.update(static_cast<double>(free_bytes)))
        return;
    const Level now = storage_.level();
    const QString left = QLocale().formattedDataSize(free_bytes, 0, QLocale::DataSizeTraditionalFormat);
    report(Storage, before, now, now == Level::Critical ? tr("Storage is full") : tr("Storage is almost full"),
           now == Level::Critical ? tr("%1 left. New messages and photos may not be saved.").arg(left)
                                  : tr("%1 left. Delete files or apps that you do not need.").arg(left));
}

void SystemWarnings::report(Kind kind, Level before, Level now, const QString &title, const QString &text)
{
    if (now == Level::None) {
        Q_EMIT cleared(kind);
        return;
    }
    // Getting better is no reason to disturb again
    if (now < before)
        return;
    shell::notify::Notification item;
    item.app_name = (kind == Battery ? tr("Battery") : tr("Storage")).toStdString();
    item.summary = title.toStdString();
    item.body = text.toStdString();
    item.timestamp_ms = QDateTime::currentMSecsSinceEpoch();
    item.urgency = now == Level::Critical ? shell::notify::Urgency::Critical : shell::notify::Urgency::Normal;
    Q_EMIT raised(kind, item);
}
