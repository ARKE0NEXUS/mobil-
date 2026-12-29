#include "shell/alert_screen.h"

#include "common/theme.h"

#include <QDateTime>
#include <QLabel>
#include <QLocale>
#include <QPainter>
#include <QPainterPath>
#include <QPushButton>
#include <QScrollArea>
#include <QScrollBar>
#include <QScroller>
#include <QVBoxLayout>

#include <algorithm>

namespace {

constexpr int MARGIN = 24;
constexpr int SIGN_SIZE = 72;
constexpr int SIGN_TOP = 48;

}  // namespace

AlertScreen::AlertScreen(QWidget *parent) : QWidget(parent)
{
    setWindowTitle(tr("Emergency warning"));
    setAccessibleName(tr("Emergency warning"));
    resize(360, 720);

    auto *root = new QVBoxLayout(this);
    // The sign is painted above the title
    root->setContentsMargins(MARGIN, SIGN_TOP + SIGN_SIZE + 20, MARGIN, MARGIN);
    root->setSpacing(8);
    const auto add_label = [this](const QString &style) {
        auto *label = new QLabel(this);
        label->setTextFormat(Qt::PlainText);
        label->setWordWrap(true);
        label->setStyleSheet(style);
        return label;
    };
    title_ = add_label(QStringLiteral("color: #FFFFFF; font-size: 28px; font-weight: 700;"));
    title_->setAlignment(Qt::AlignHCenter);
    root->addWidget(title_);
    time_ = add_label(QStringLiteral("color: #FEE2E2; font-size: 14px;"));
    time_->setAlignment(Qt::AlignHCenter);
    root->addWidget(time_);
    root->addSpacing(8);

    text_ = add_label(QStringLiteral("color: #FFFFFF; font-size: 20px;"));
    text_->setAlignment(Qt::AlignLeft | Qt::AlignTop);
    scroll_ = new QScrollArea(this);
    scroll_->setWidgetResizable(true);
    scroll_->setFrameShape(QFrame::NoFrame);
    scroll_->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    scroll_->setWidget(text_);
    // White text needs the red of the screen behind it
    text_->setAutoFillBackground(false);
    scroll_->viewport()->setAutoFillBackground(false);
    QScroller::grabGesture(scroll_->viewport(), QScroller::LeftMouseButtonGesture);
    root->addWidget(scroll_, 1);

    auto *hint = add_label(QStringLiteral("color: #FEE2E2; font-size: 14px;"));
    hint->setAlignment(Qt::AlignHCenter);
    hint->setText(tr("You can read it again in Messages."));
    root->addWidget(hint);

    auto *close = new QPushButton(tr("I have read it"), this);
    close->setAccessibleName(close->text());
    close->setMinimumHeight(56);
    close->setStyleSheet(
        QStringLiteral("QPushButton { color: #991B1B; background: #FFFFFF; border: none; border-radius: 16px;"
                       " font-size: 17px; font-weight: 700; }"
                       "QPushButton:pressed { background: #FEE2E2; }"));
    connect(close, &QPushButton::clicked, this, [this] {
        const std::uint32_t id = active_id();
        remove(id);
        Q_EMIT acknowledged(id);
    });
    root->addWidget(close);
}

void AlertScreen::present(const shell::notify::Notification &item)
{
    waiting_.push_back(item);
    show_newest();
}

void AlertScreen::remove(std::uint32_t id)
{
    const auto last = std::remove_if(waiting_.begin(), waiting_.end(),
                                     [id](const shell::notify::Notification &item) { return item.id == id; });
    if (last == waiting_.end())
        return;
    waiting_.erase(last, waiting_.end());
    show_newest();
}

void AlertScreen::bring_to_front()
{
    if (waiting_.empty())
        return;
    // Within a layer the surface that was opened last is on top
    hide();
    show();
}

void AlertScreen::show_newest()
{
    if (waiting_.empty()) {
        hide();
        return;
    }
    const auto &item = waiting_.back();
    title_->setText(QString::fromStdString(item.summary));
    text_->setText(QString::fromStdString(item.body));
    time_->setText(QLocale().toString(QDateTime::fromMSecsSinceEpoch(item.timestamp_ms), QLocale::ShortFormat));
    scroll_->verticalScrollBar()->setValue(0);
    bring_to_front();
}

void AlertScreen::paintEvent(QPaintEvent *)
{
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.fillRect(rect(), QColor(0x99, 0x1B, 0x1B));

    const QRectF sign((width() - SIGN_SIZE) / 2.0, SIGN_TOP, SIGN_SIZE, SIGN_SIZE);
    QPainterPath triangle;
    triangle.moveTo(sign.center().x(), sign.top() + 6);
    triangle.lineTo(sign.right() - 4, sign.bottom() - 8);
    triangle.lineTo(sign.left() + 4, sign.bottom() - 8);
    triangle.closeSubpath();
    painter.setPen(QPen(Qt::white, 6, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    painter.drawPath(triangle);
    const qreal middle = sign.center().x();
    painter.drawLine(QPointF(middle, sign.top() + 28), QPointF(middle, sign.top() + 42));
    painter.drawPoint(QPointF(middle, sign.top() + 53));
}
