#include "shell/call_panel.h"

#include "common/dbus_contract.h"
#include "common/log.h"
#include "common/theme.h"

#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QHBoxLayout>
#include <QLabel>
#include <QPushButton>
#include <QStyleOptionButton>
#include <QStylePainter>
#include <QVBoxLayout>

#include <algorithm>

// A ready message. The user may have written a long one: it is cut on the card, not in the message.
class ReadyButton : public QPushButton
{
public:
    explicit ReadyButton(QWidget *parent) : QPushButton(parent)
    {
        // As wide as the card, whatever the text
        setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
    }

    void set_message(const QString &message)
    {
        setAccessibleName(message);
        setText(QString(message).replace(QLatin1Char('&'), QLatin1String("&&")));
    }
    QString message() const { return accessibleName(); }

protected:
    void paintEvent(QPaintEvent *) override
    {
        // Border and padding of `secondary_button_style`
        constexpr int MARGIN = 18;
        QStyleOptionButton option;
        initStyleOption(&option);
        option.text = fontMetrics()
                          .elidedText(message(), Qt::ElideRight, width() - 2 * MARGIN)
                          .replace(QLatin1Char('&'), QLatin1String("&&"));
        QStylePainter(this).drawControl(QStyle::CE_PushButton, option);
    }
};

namespace {

QLabel *add_line(QVBoxLayout *layout, const QString &style, QWidget *parent)
{
    auto *label = new QLabel(parent);
    label->setAlignment(Qt::AlignHCenter);
    label->setWordWrap(true);
    label->setTextFormat(Qt::PlainText);
    label->setStyleSheet(style);
    layout->addWidget(label);
    return label;
}

QDBusMessage telephony_call(const QString &method)
{
    return QDBusMessage::createMethodCall(shell::dbus::TELEPHONY_SERVICE, shell::dbus::TELEPHONY_PATH,
                                          shell::dbus::TELEPHONY_SERVICE, method);
}

// Hidden callers, emergency services and short numbers cannot receive a message.
bool can_receive_message(const QString &number)
{
    constexpr int SHORTEST = 7;
    return std::count_if(number.begin(), number.end(), [](QChar c) { return c.isDigit(); }) >= SHORTEST;
}

}  // namespace

CallPanel::CallPanel(QWidget *parent) : QFrame(parent)
{
    setMaximumWidth(380);
    setStyleSheet(shell::theme::call_box_style());

    auto *layout = new QVBoxLayout(this);
    layout->setContentsMargins(18, 22, 18, 18);
    layout->setSpacing(8);
    state_label_ = add_line(layout, QStringLiteral("color: #475569; font-size: 15px; font-weight: 600; border: none;"), this);
    name_label_ = add_line(layout, QStringLiteral("color: #0F172A; font-size: 24px; font-weight: 700; border: none;"), this);
    number_label_ = add_line(layout, QStringLiteral("color: #475569; font-size: 15px; border: none;"), this);
    layout->addSpacing(12);

    auto *row = new QHBoxLayout;
    row->setSpacing(12);
    end_button_ = new QPushButton(tr("Hang up"), this);
    end_button_->setAccessibleName(tr("Hang up"));
    end_button_->setFocusPolicy(Qt::NoFocus);
    end_button_->setMinimumHeight(56);
    end_button_->setStyleSheet(shell::theme::danger_button_style());
    connect(end_button_, &QPushButton::clicked, this, [this] { send(QStringLiteral("HangUp")); });
    answer_button_ = new QPushButton(tr("Answer"), this);
    answer_button_->setAccessibleName(tr("Answer"));
    answer_button_->setFocusPolicy(Qt::NoFocus);
    answer_button_->setMinimumHeight(56);
    answer_button_->setStyleSheet(shell::theme::answer_button_style());
    connect(answer_button_, &QPushButton::clicked, this, [this] { send(QStringLiteral("Answer")); });
    row->addWidget(end_button_, 1);
    row->addWidget(answer_button_, 1);
    layout->addLayout(row);

    const auto place = [](QPushButton *button, QVBoxLayout *column) {
        button->setFocusPolicy(Qt::NoFocus);
        button->setMinimumHeight(48);
        button->setStyleSheet(shell::theme::secondary_button_style());
        column->addWidget(button);
    };
    const auto add_button = [place](const QString &text, QWidget *owner, QVBoxLayout *column) {
        auto *button = new QPushButton(text, owner);
        button->setAccessibleName(text);
        place(button, column);
        return button;
    };
    const auto choose = [this](bool on) {
        choosing_ = on;
        update_lines();
    };
    message_button_ = add_button(tr("Decline with a message"), this, layout);
    connect(message_button_, &QPushButton::clicked, this, [choose] { choose(true); });

    messages_ = new QWidget(this);
    auto *messages = new QVBoxLayout(messages_);
    messages->setContentsMargins(0, 0, 0, 0);
    messages->setSpacing(6);
    for (const QString &text : {tr("I can't talk now. I'll call back."), tr("I'm on my way."),
                                tr("I'm in a meeting."), tr("Please send me a message.")}) {
        auto *button = new ReadyButton(messages_);
        button->set_message(text);
        place(button, messages);
        ready_buttons_ << button;
        connect(button, &QPushButton::clicked, this, [this, choose, button] {
            choose(false);
            send(QStringLiteral("DeclineWith"), {button->message()});
        });
    }
    auto *back_button = add_button(tr("Back"), messages_, messages);
    back_button->setStyleSheet(shell::theme::action_button_style(14));
    connect(back_button, &QPushButton::clicked, this, [choose] { choose(false); });
    layout->addWidget(messages_);

    unlock_button_ = new QPushButton(tr("Unlock phone"), this);
    unlock_button_->setAccessibleName(tr("Unlock phone"));
    unlock_button_->setFocusPolicy(Qt::NoFocus);
    unlock_button_->setMinimumHeight(48);
    unlock_button_->setStyleSheet(shell::theme::secondary_button_style());
    connect(unlock_button_, &QPushButton::clicked, this, [this] {
        compact_ = true;
        update_lines();
        Q_EMIT call_changed(true);
    });
    layout->addWidget(unlock_button_);

    QDBusConnection bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return;
    bus.connect(shell::dbus::TELEPHONY_SERVICE, shell::dbus::TELEPHONY_PATH, shell::dbus::TELEPHONY_SERVICE,
                QStringLiteral("CallChanged"), this, SLOT(show_call(QString, QString, QString, bool, uint, QString)));
    ask_current_call();
}

// The lock screen may start, or restart after a crash, while a call is in progress.
void CallPanel::ask_current_call()
{
    QDBusMessage msg = telephony_call(QStringLiteral("CurrentCall"));
    msg.setAutoStartService(false);
    auto *watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(msg), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher *self) {
        const QDBusPendingReply<QString, QString, QString, bool, uint, QString> reply = *self;
        self->deleteLater();
        if (!reply.isError())
            show_call(reply.argumentAt<0>(), reply.argumentAt<1>(), reply.argumentAt<2>(), reply.argumentAt<3>(),
                      reply.argumentAt<4>(), reply.argumentAt<5>());
    });
}

// The user can change them in the phone app. Until the answer the original texts are offered.
void CallPanel::ask_ready_messages()
{
    const QDBusConnection bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return;
    auto *watcher =
        new QDBusPendingCallWatcher(bus.asyncCall(telephony_call(QStringLiteral("ReadyMessages"))), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher *self) {
        const QDBusPendingReply<QStringList> reply = *self;
        self->deleteLater();
        if (reply.isError())
            return;
        const QStringList texts = reply.value();
        for (qsizetype i = 0; i < std::min(texts.size(), ready_buttons_.size()); ++i)
            ready_buttons_[i]->set_message(texts[i]);
    });
}

void CallPanel::send(const QString &method, const QList<QVariant> &arguments)
{
    QDBusMessage msg = telephony_call(method);
    msg.setArguments(arguments);
    auto *watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(msg), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [method](QDBusPendingCallWatcher *self) {
        if (self->isError())
            shell::log_line(QStringLiteral("PARDUSM-LOCK %1 failed: %2").arg(method, self->error().message()));
        self->deleteLater();
    });
}

void CallPanel::show_call(const QString &state, const QString &number, const QString &name, bool incoming,
                          uint seconds, const QString &sim)
{
    Q_UNUSED(incoming)
    Q_UNUSED(seconds)
    has_call_ = state != QLatin1String("none") && !state.isEmpty();
    const bool rang = rings_;
    rings_ = state == QLatin1String("incoming");
    if (rings_ && !rang)
        ask_ready_messages();
    if (rings_ || !has_call_)
        compact_ = false;
    if (!rings_ || number != number_label_->text())
        choosing_ = false;
    if (has_call_) {
        state_label_->setText(rings_                                    ? tr("Incoming call")
                              : state == QLatin1String("active")   ? tr("In call")
                              : state == QLatin1String("held")     ? tr("On hold")
                              : state == QLatin1String("alerting") ? tr("Ringing...")
                                                                   : tr("Calling..."));
        if (!sim.isEmpty())
            state_label_->setText(state_label_->text() + QStringLiteral(" \u00B7 ") + sim);
        name_label_->setText(name);
        number_label_->setText(number);
        end_button_->setText(rings_ ? tr("Decline") : tr("Hang up"));
        end_button_->setAccessibleName(end_button_->text());
    }
    update_lines();
    Q_EMIT call_changed(has_call_);
}

void CallPanel::update_lines()
{
    state_label_->setVisible(!compact_);
    name_label_->setVisible(!compact_);
    number_label_->setVisible(!compact_ && !number_label_->text().isEmpty()
                              && number_label_->text() != name_label_->text());
    // Hide first, so the card never has to fit both
    if (choosing_) {
        for (QWidget *button : {end_button_, answer_button_, message_button_})
            button->hide();
    }
    messages_->setVisible(choosing_);
    end_button_->setVisible(!choosing_);
    answer_button_->setVisible(rings_ && !choosing_);
    message_button_->setVisible(rings_ && !choosing_ && can_receive_message(number_label_->text()));
    unlock_button_->setVisible(!compact_ && !rings_);
}
