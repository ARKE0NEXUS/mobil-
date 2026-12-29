#include "shell/recent_apps_view.h"

#include "common/dbus_contract.h"
#include "common/log.h"
#include "common/painter_utils.h"
#include "common/theme.h"
#include "core/layout_catalog.h"
#include "platform/toplevel_tracker.h"
#include "shell/app_icon_painter.h"

#include <QDBusConnection>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QMouseEvent>
#include <QPainter>
#include <QPushButton>
#include <QScrollArea>
#include <QScroller>
#include <QVBoxLayout>

#include <algorithm>
#include <cmath>
#include <string>

namespace {

std::string normalize_desktop_id(const std::string &app_id)
{
    if (app_id.size() >= 8 && app_id.compare(app_id.size() - 8, 8, ".desktop") == 0)
        return app_id;
    return app_id + ".desktop";
}

}  // namespace

RecentCard::RecentCard(const shell::recents::RecentCard &card, QWidget *parent)
    : QWidget(parent), card_(card)
{
    title_ = card_.title.empty()
                 ? (card_.app_id.empty() ? tr("Application") : QString::fromStdString(card_.app_id))
                 : QString::fromStdString(card_.title);
    setAccessibleName(tr("Open application: %1").arg(title_));
    setFixedHeight(HEIGHT);
    setMinimumWidth(140);
    setMaximumWidth(220);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);

    auto *root = new QVBoxLayout(this);
    root->setContentsMargins(8, 8, 8, 8);
    auto *controls = new QHBoxLayout;

    auto *pin_btn = new QPushButton(card_.pinned ? QStringLiteral("★") : QStringLiteral("☆"), this);
    pin_btn->setAccessibleName(card_.pinned ? tr("Unpin application") : tr("Pin application"));
    pin_btn->setFixedSize(40, 40);
    pin_btn->setStyleSheet(card_.pinned
                               ? QStringLiteral(
                                     "QPushButton { color: #0369A1; background: #E0F2FE; border: none;"
                                     " border-radius: 14px; font-size: 17px; }")
                               : QStringLiteral(
                                     "QPushButton { color: #475569; background: transparent; border: none;"
                                     " border-radius: 14px; font-size: 17px; }"
                                     "QPushButton:pressed { background: #E0F2FE; }"));
    connect(pin_btn, &QPushButton::clicked, this, [this] { Q_EMIT pin_toggled(card_.id); });

    auto *close_btn = new QPushButton(QStringLiteral("×"), this);
    close_btn->setAccessibleName(tr("Close application"));
    close_btn->setFixedSize(40, 40);
    close_btn->setStyleSheet(QStringLiteral(
        "QPushButton { color: #475569; background: transparent; border: none;"
        " border-radius: 14px; font-size: 21px; }"
        "QPushButton:pressed { background: #E0F2FE; }"));
    connect(close_btn, &QPushButton::clicked, this, [this] { Q_EMIT close_requested(card_.id); });

    controls->addWidget(pin_btn);
    controls->addStretch(1);
    controls->addWidget(close_btn);
    root->addLayout(controls);
    root->addStretch(1);
}

// We have no picture of another program's window, so the card shows what is known about it:
// its icon, its name and whether it is the one in front.
void RecentCard::paintEvent(QPaintEvent *)
{
    QPainter painter(this);
    painter.setRenderHints(QPainter::Antialiasing | QPainter::TextAntialiasing);
    painter.setOpacity(std::clamp(1.0 + drag_dy_ / 180.0, 0.25, 1.0));
    painter.translate(0.0, drag_dy_);

    const std::string desktop_id = normalize_desktop_id(card_.app_id);
    const QColor accent(QString::fromLatin1(shell::layout::ICON_COLORS[shell::layout::color_index(desktop_id)]));

    const QRectF frame = QRectF(rect()).adjusted(1.0, 1.0, -1.0, -1.0);
    painter.setPen(card_.active ? QPen(shell::theme::ACCENT, 2.0) : QPen(QColor(15, 23, 42, 20), 1.0));
    painter.setBrush(Qt::white);
    painter.drawRoundedRect(frame, 22.0, 22.0);

    constexpr double ICON = 68.0;
    shell::icons::paint_bespoke_artwork(painter, QRectF(frame.center().x() - ICON / 2.0, 52.0, ICON, ICON), desktop_id,
                                        title_, accent);

    QFont name_font = font();
    name_font.setPixelSize(15);
    name_font.setWeight(QFont::DemiBold);
    painter.setFont(name_font);
    painter.setPen(shell::theme::TEXT_PRIMARY);
    const double text_width = frame.width() - 24.0;
    painter.drawText(QRectF(frame.left() + 12.0, 132.0, text_width, 22.0), Qt::AlignCenter,
                     painter.fontMetrics().elidedText(title_, Qt::ElideRight, qRound(text_width)));

    if (card_.active) {
        QFont state_font = font();
        state_font.setPixelSize(12);
        state_font.setWeight(QFont::Medium);
        painter.setFont(state_font);
        painter.setPen(shell::theme::ACCENT);
        painter.drawText(QRectF(frame.left() + 12.0, 154.0, text_width, 18.0), Qt::AlignCenter, tr("In use"));
    }
}

void RecentCard::mousePressEvent(QMouseEvent *ev)
{
    if (ev->button() == Qt::LeftButton) {
        dragging_ = true;
        drag_origin_ = ev->position();
        drag_dy_ = 0.0;
        drag_timer_.start();
    }
    QWidget::mousePressEvent(ev);
}

void RecentCard::mouseMoveEvent(QMouseEvent *ev)
{
    if (dragging_) {
        const double dy = ev->position().y() - drag_origin_.y();
        drag_dy_ = std::min(0.0, dy);
        update();
    }
    QWidget::mouseMoveEvent(ev);
}

void RecentCard::mouseReleaseEvent(QMouseEvent *ev)
{
    if (ev->button() == Qt::LeftButton && dragging_) {
        dragging_ = false;
        const QPointF delta = ev->position() - drag_origin_;
        const double dt = std::max(1.0, static_cast<double>(drag_timer_.elapsed()));
        const double vy = delta.y() / dt;
        drag_dy_ = 0.0;
        update();
        if (shell::recents::is_swipe_up_close(delta.y(), vy)) {
            Q_EMIT close_requested(card_.id);
            return;
        }
        if (std::abs(delta.x()) < 16.0 && std::abs(delta.y()) < 16.0) {
            Q_EMIT activated(card_.id);
            return;
        }
    }
    QWidget::mouseReleaseEvent(ev);
}

RecentAppsView::RecentAppsView(ToplevelTracker *tracker, bool register_dbus, QWidget *parent)
    : QWidget(parent), tracker_(tracker)
{
    setWindowTitle(tr("Mobile OS recent apps"));
    setAccessibleName(tr("Recent applications screen"));
    setAttribute(Qt::WA_TranslucentBackground);
    resize(390, 844);

    auto *root = new QVBoxLayout(this);
    root->setContentsMargins(16, 20, 16, 20);
    root->setSpacing(10);

    auto *header_row = new QHBoxLayout;
    header_row->setSpacing(6);
    title_label_ = new QLabel(tr("Recent Apps"), this);
    title_label_->setStyleSheet(QStringLiteral("color: #13222B; font-size: 24px; font-weight: 700;"));

    auto *close_view_btn = new QPushButton(tr("Close"), this);
    close_view_btn->setAccessibleName(tr("Close recent applications"));
    close_view_btn->setMinimumHeight(40);
    close_view_btn->setStyleSheet(QStringLiteral(
        "QPushButton { color: #13222B; background: #FFFFFF; border: 1px solid rgba(15,23,42,20);"
        " border-radius: 14px; padding: 3px 16px; font-size: 14px; font-weight: 600; }"
        "QPushButton:pressed { background: rgba(224,242,244,230); }"));
    connect(close_view_btn, &QPushButton::clicked, this, &RecentAppsView::Close);

    header_row->addWidget(title_label_, 1);
    header_row->addWidget(close_view_btn);
    root->addLayout(header_row);

    scroll_area_ = new QScrollArea(this);
    scroll_area_->setFrameShape(QFrame::NoFrame);
    scroll_area_->setWidgetResizable(true);
    scroll_area_->setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    scroll_area_->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    scroll_area_->setAutoFillBackground(false);
    scroll_area_->viewport()->setAutoFillBackground(false);
    scroll_area_->setStyleSheet(QStringLiteral("QScrollArea { background: transparent; border: none; }"));
    scroll_area_->viewport()->setStyleSheet(QStringLiteral("background: transparent;"));
    QScroller::grabGesture(scroll_area_->viewport(), QScroller::TouchGesture);

    strip_widget_ = new QWidget(scroll_area_);
    strip_widget_->setAutoFillBackground(false);
    strip_widget_->setStyleSheet(QStringLiteral("background: transparent;"));
    grid_layout_ = new QGridLayout(strip_widget_);
    grid_layout_->setContentsMargins(0, 6, 0, 12);
    grid_layout_->setSpacing(12);
    grid_layout_->setAlignment(Qt::AlignTop | Qt::AlignHCenter);
    scroll_area_->setWidget(strip_widget_);
    root->addWidget(scroll_area_, 1);

    close_all_btn_ = new QPushButton(tr("Close all"), this);
    close_all_btn_->setAccessibleName(tr("Close all applications"));
    close_all_btn_->setMinimumHeight(48);
    close_all_btn_->setStyleSheet(QStringLiteral(
        "QPushButton { color: #0F172A; background: #FFFFFF;"
        " border: 1px solid rgba(15,23,42,20); border-radius: 16px;"
        " padding: 4px 28px; font-size: 15px; font-weight: 600; }"
        "QPushButton:pressed { background: #E0F2FE; }"));
    connect(close_all_btn_, &QPushButton::clicked, this, [this] {
        if (tracker_)
            close_unpinned(tracker_->windows());
    });
    auto *bottom_row = new QHBoxLayout;
    bottom_row->addStretch(1);
    bottom_row->addWidget(close_all_btn_);
    bottom_row->addStretch(1);
    root->addLayout(bottom_row);

    if (tracker_) {
        connect(tracker_, &ToplevelTracker::changed, this, &RecentAppsView::sync_from_tracker);
        sync_from_tracker();
    } else {
        shell::core::WindowList empty_list;
        refresh_from_list(empty_list);
    }

    if (register_dbus) {
        QDBusConnection bus = QDBusConnection::sessionBus();
        if (bus.isConnected()) {
            dbus_ready_ = bus.registerService(shell::dbus::RECENTS_SERVICE)
                          && bus.registerObject(shell::dbus::RECENTS_PATH, this,
                                                QDBusConnection::ExportScriptableSlots);
        }
    }
}

void RecentAppsView::set_layer_shell(bool enabled)
{
    layer_shell_ = enabled;
    const auto yn = [](bool b) { return b ? QStringLiteral("yes") : QStringLiteral("no"); };
    const bool has_wm = tracker_ && tracker_->is_ready();
    shell::log_line(QStringLiteral("PARDUSM-RECENTS ready: layer-shell=%1 dbus=%2 window-mgmt=%3")
                        .arg(yn(layer_shell_), yn(dbus_ready_), yn(has_wm)));
}

void RecentAppsView::sync_from_tracker()
{
    if (!tracker_)
        return;
    refresh_from_list(tracker_->windows());
}

void RecentAppsView::refresh_from_list(const shell::core::WindowList &windows)
{
    model_.prune_closed(windows);
    const auto cards = model_.build_cards(windows);
    card_count_ = static_cast<int>(cards.size());

    title_label_->setText(cards.empty() ? tr("Recent Apps") : tr("Recent Apps (%1)").arg(cards.size()));
    close_all_btn_->setVisible(!model_.closable_ids(windows).empty());

    shell::theme::clear_layout(grid_layout_);
    grid_layout_->setAlignment(cards.empty() ? Qt::AlignCenter : Qt::AlignTop | Qt::AlignHCenter);
    if (cards.empty()) {
        auto *empty_box = new QWidget(strip_widget_);
        auto *empty_layout = new QVBoxLayout(empty_box);
        empty_layout->setAlignment(Qt::AlignCenter);
        empty_layout->setSpacing(14);
        auto *empty_lbl = new QLabel(tr("No open applications"), empty_box);
        empty_lbl->setAlignment(Qt::AlignCenter);
        empty_lbl->setStyleSheet(QStringLiteral("color: #475569; font-size: 17px; font-weight: 500;"));
        auto *home_btn = new QPushButton(tr("Go to home screen"), empty_box);
        home_btn->setAccessibleName(tr("Go to home screen"));
        home_btn->setMinimumHeight(44);
        home_btn->setStyleSheet(shell::theme::primary_button_style(14));
        connect(home_btn, &QPushButton::clicked, this, &RecentAppsView::return_home);
        empty_layout->addWidget(empty_lbl);
        empty_layout->addWidget(home_btn, 0, Qt::AlignCenter);
        grid_layout_->addWidget(empty_box, 0, 0, 1, 2, Qt::AlignCenter);
        return;
    }

    for (std::size_t idx = 0; idx < cards.size(); ++idx) {
        auto *card = new RecentCard(cards[idx], strip_widget_);
        connect(card, &RecentCard::activated, this, &RecentAppsView::activate_card);
        connect(card, &RecentCard::close_requested, this, &RecentAppsView::close_card);
        connect(card, &RecentCard::pin_toggled, this, &RecentAppsView::toggle_card_pin);
        grid_layout_->addWidget(card, static_cast<int>(idx / 2), static_cast<int>(idx % 2));
    }
}

void RecentAppsView::close_unpinned(const shell::core::WindowList &windows)
{
    const auto targets = model_.closable_ids(windows);
    if (tracker_) {
        for (const std::uint32_t id : targets)
            tracker_->close_window(id);
    }
    shell::log_line(QStringLiteral("PARDUSM-RECENTS close all: %1 windows").arg(targets.size()));
    if (model_.pinned_count() == 0)
        return_home();
}

void RecentAppsView::activate_card(std::uint32_t id)
{
    shell::dbus::notify_shell(QStringLiteral("ReturnToApp"));
    if (tracker_)
        tracker_->activate_window(id);
    Close();
}

void RecentAppsView::close_card(std::uint32_t id)
{
    model_.set_pinned(id, false);
    if (tracker_)
        tracker_->close_window(id);
}

void RecentAppsView::toggle_card_pin(std::uint32_t id)
{
    model_.toggle_pinned(id);
    sync_from_tracker();
}

void RecentAppsView::return_home()
{
    if (tracker_)
        tracker_->minimize_all();
    shell::dbus::notify_shell(QStringLiteral("GoHome"));
    Close();
}

void RecentAppsView::Open()
{
    sync_from_tracker();
    show();
    raise();
    activateWindow();
    shell::log_line(QStringLiteral("PARDUSM-RECENTS screen: open (cards=%1)").arg(card_count_));
}

void RecentAppsView::Close()
{
    if (!isVisible())
        return;
    hide();
    shell::log_line(QStringLiteral("PARDUSM-RECENTS screen: closed"));
}

void RecentAppsView::Toggle()
{
    if (isVisible())
        Close();
    else
        Open();
}

int RecentAppsView::OpenCount() const
{
    return card_count_;
}

void RecentAppsView::paintEvent(QPaintEvent *)
{
    QPainter painter(this);
    shell::gfx::paint_daylight_wallpaper(painter, size(), false);
    painter.fillRect(rect(), QColor(255, 255, 255, 118));
}

void RecentAppsView::keyPressEvent(QKeyEvent *ev)
{
    if (ev->key() == Qt::Key_Escape) {
        Close();
        return;
    }
    QWidget::keyPressEvent(ev);
}
