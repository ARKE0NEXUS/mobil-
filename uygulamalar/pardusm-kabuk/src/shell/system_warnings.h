// Warnings of the phone itself: battery almost empty, storage almost full (SystemWarnings).
#pragma once

#include "core/low_watch.h"
#include "core/notification_store.h"

#include <QObject>
#include <QTimer>

class SystemWarnings : public QObject
{
    Q_OBJECT

public:
    enum Kind { Battery, Storage, KindCount };

    explicit SystemWarnings(QObject *parent = nullptr);

    // Follows UPower and the free space of the home folder from now on.
    void start();
    void battery_changed(bool present, double percent, uint state);
    void storage_changed(qint64 free_bytes, qint64 total_bytes);

Q_SIGNALS:
    void raised(SystemWarnings::Kind kind, const shell::notify::Notification &item);
    void cleared(SystemWarnings::Kind kind);

private Q_SLOTS:
    void look_at_battery();

private:
    void look_at_storage();
    void report(Kind kind, shell::warn::Level before, shell::warn::Level now, const QString &title,
                const QString &text);

    shell::warn::LowWatch battery_;
    shell::warn::LowWatch storage_;
    QTimer timer_;
};
