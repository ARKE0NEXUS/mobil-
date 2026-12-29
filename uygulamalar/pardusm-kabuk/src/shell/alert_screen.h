// Emergency warning that fills the screen until someone has read it (AlertScreen).
#pragma once

#include "core/notification_store.h"

#include <QWidget>

#include <cstdint>
#include <vector>

class QLabel;
class QScrollArea;

class AlertScreen : public QWidget
{
    Q_OBJECT

public:
    explicit AlertScreen(QWidget *parent = nullptr);

    // The newest warning is shown first; the others wait behind it.
    void present(const shell::notify::Notification &item);
    void remove(std::uint32_t id);
    // Above a surface that was opened later, such as the lock screen.
    void bring_to_front();
    std::uint32_t active_id() const { return waiting_.empty() ? 0 : waiting_.back().id; }

Q_SIGNALS:
    void acknowledged(std::uint32_t id);

protected:
    void paintEvent(QPaintEvent *) override;

private:
    void show_newest();

    std::vector<shell::notify::Notification> waiting_;
    QLabel *title_ = nullptr;
    QLabel *time_ = nullptr;
    QLabel *text_ = nullptr;
    QScrollArea *scroll_ = nullptr;
};
