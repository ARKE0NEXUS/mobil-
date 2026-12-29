#include "shell/sim_panel.h"

#include "common/dbus_contract.h"
#include "common/log.h"
#include "common/theme.h"
#include "core/layout_catalog.h"
#include "shell/lock_screen.h"

#include <QDBusArgument>
#include <QDBusPendingCallWatcher>
#include <QGridLayout>
#include <QLabel>
#include <QPushButton>
#include <QVBoxLayout>

#include <strings.h>
#include <utility>

namespace {

// MMModemLock
constexpr uint LOCK_PIN = 2;
constexpr uint LOCK_PUK = 4;

constexpr int PIN_MIN = 4;
constexpr int PIN_MAX = 8;
constexpr int PUK_LENGTH = 8;
// The card itself can take several seconds
constexpr int ANSWER_TIMEOUT_MS = 60000;

const QString HINT_STYLE = QStringLiteral("color: #475569; font-size: 14px; border: none;");
const QString PROBLEM_STYLE = QStringLiteral("color: #B91C1C; font-size: 14px; font-weight: 600; border: none;");

void wipe(QString &text)
{
    if (!text.isEmpty())
        ::explicit_bzero(static_cast<void *>(text.data()), static_cast<std::size_t>(text.size()) * sizeof(QChar));
    text.clear();
}

QDBusMessage telephony_call(const QString &method)
{
    return QDBusMessage::createMethodCall(shell::dbus::TELEPHONY_SERVICE, shell::dbus::TELEPHONY_PATH,
                                          shell::dbus::TELEPHONY_SERVICE, method);
}

QVector<SimLock> parse_sims(const QDBusMessage &reply)
{
    QVector<SimLock> sims;
    if (reply.type() != QDBusMessage::ReplyMessage || reply.signature() != QLatin1String("a(ssusbiuuubb)"))
        return sims;
    const auto list = reply.arguments().constFirst().value<QDBusArgument>();
    list.beginArray();
    while (!list.atEnd()) {
        SimLock sim;
        uint slot = 0;
        QString network;
        bool in_use = false;
        int state = 0;
        uint signal = 0;
        bool for_calls = false;
        bool for_messages = false;
        list.beginStructure();
        list >> sim.id >> sim.name >> slot >> network >> in_use >> state >> signal >> sim.lock >> sim.retries
            >> for_calls >> for_messages;
        list.endStructure();
        if (in_use)
            sims.append(sim);
    }
    list.endArray();
    return sims;
}

}  // namespace

SimPanel::SimPanel(QWidget *parent) : QFrame(parent)
{
    setMaximumWidth(380);
    setStyleSheet(shell::theme::sim_box_style());

    auto *layout = new QVBoxLayout(this);
    layout->setContentsMargins(14, 16, 14, 14);
    layout->setSpacing(8);
    const auto add_label = [this, layout](const QString &style) {
        auto *label = new QLabel(this);
        label->setAlignment(Qt::AlignHCenter);
        label->setWordWrap(true);
        label->setTextFormat(Qt::PlainText);
        label->setStyleSheet(style);
        layout->addWidget(label);
        return label;
    };
    title_label_ = add_label(QStringLiteral("color: #0F172A; font-size: 19px; font-weight: 700; border: none;"));
    hint_label_ = add_label(HINT_STYLE);
    entry_label_ = add_label(
        QStringLiteral("color: #0F172A; font-size: 24px; font-weight: 700; letter-spacing: 4px; border: none;"));
    entry_label_->setMinimumHeight(34);

    keypad_ = new QWidget(this);
    auto *grid = new QGridLayout(keypad_);
    grid->setContentsMargins(0, 0, 0, 0);
    grid->setSpacing(8);
    constexpr int KEY_DIAMETER = 70;
    const auto add_key = [this, grid](const QString &label, const char *glyph, int row, int column) {
        auto *key = new KeypadButton(label, glyph, KEY_DIAMETER, keypad_);
        key->set_diameter(KEY_DIAMETER);
        grid->addWidget(key, row, column);
        return key;
    };
    for (int digit = 0; digit <= 9; ++digit) {
        const int cell = digit == 0 ? 10 : digit - 1;
        auto *key = add_key(QString::number(digit), nullptr, cell / 3, cell % 3);
        key->setAccessibleName(tr("Key %1").arg(digit));
        connect(key, &QAbstractButton::clicked, this, [this, digit] { append_digit(QChar(u'0' + digit)); });
    }
    connect(add_key(tr("Delete"), shell::layout::BACKSPACE_GLYPH, 3, 0), &QAbstractButton::clicked, this,
            &SimPanel::backspace);
    connect(add_key(tr("Confirm"), shell::layout::CONFIRM_GLYPH, 3, 2), &QAbstractButton::clicked, this,
            &SimPanel::submit);
    layout->addWidget(keypad_, 0, Qt::AlignHCenter);

    back_button_ = new QPushButton(tr("Back to lock screen"), this);
    back_button_->setAccessibleName(tr("Back to lock screen"));
    back_button_->setFocusPolicy(Qt::NoFocus);
    back_button_->setMinimumHeight(44);
    back_button_->setStyleSheet(shell::theme::secondary_button_style());
    connect(back_button_, &QPushButton::clicked, this, &SimPanel::close_requested);
    layout->addWidget(back_button_);

    QDBusConnection bus = QDBusConnection::sessionBus();
    if (bus.isConnected())
        bus.connect(shell::dbus::TELEPHONY_SERVICE, shell::dbus::TELEPHONY_PATH, shell::dbus::TELEPHONY_SERVICE,
                    QStringLiteral("NetworkChanged"), this, SLOT(refresh()));
}

SimPanel::~SimPanel()
{
    wipe(entry_);
    wipe(puk_);
    wipe(new_pin_);
}

void SimPanel::refresh()
{
    // The signal strength changes often; nobody sees the answer while the phone is unlocked
    if (!window()->isVisible() || !QDBusConnection::sessionBus().isConnected())
        return;
    if (asking_) {
        ask_again_ = true;
        return;
    }
    asking_ = true;
    QDBusMessage msg = telephony_call(QStringLiteral("Sims"));
    msg.setAutoStartService(false);
    auto *watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(msg), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher *self) {
        self->deleteLater();
        asking_ = false;
        if (!self->isError())
            show_sims(parse_sims(self->reply()));
        if (ask_again_) {
            ask_again_ = false;
            refresh();
        }
    });
}

void SimPanel::show_sims(const QVector<SimLock> &sims)
{
    // A card that waits for its PIN goes first: the other one needs a letter from the operator
    SimLock next;
    for (const uint lock : {LOCK_PIN, LOCK_PUK}) {
        for (const SimLock &sim : sims) {
            if (next.id.isEmpty() && sim.lock == lock)
                next = sim;
        }
    }
    const bool other = next.id != sim_.id || next.lock != sim_.lock;
    sim_ = next;
    if (other)
        reset();
    else
        update_entry();
    Q_EMIT sims_changed();
}

SimPanel::Step SimPanel::first_step() const
{
    return sim_.lock == LOCK_PUK ? Step::Puk : Step::Pin;
}

void SimPanel::reset()
{
    wipe(puk_);
    wipe(new_pin_);
    start(first_step());
}

void SimPanel::start(Step step)
{
    step_ = step;
    wipe(entry_);
    set_problem(QString());
}

void SimPanel::append_digit(QChar digit)
{
    if (sending_ || !has_locked_sim() || entry_.size() >= (step_ == Step::Puk ? PUK_LENGTH : PIN_MAX))
        return;
    entry_.append(digit);
    set_problem(QString());
}

void SimPanel::backspace()
{
    if (sending_ || entry_.isEmpty())
        return;
    entry_.chop(1);
    set_problem(QString());
}

// Codes that cannot be right are not sent, because every wrong one costs an attempt.
void SimPanel::submit()
{
    if (sending_ || !has_locked_sim() || entry_.isEmpty())
        return;
    if (step_ == Step::Puk) {
        if (entry_.size() != PUK_LENGTH) {
            set_problem(tr("The PUK code has 8 digits."));
            return;
        }
        puk_ = std::move(entry_);
        start(Step::NewPin);
        return;
    }
    if (entry_.size() < PIN_MIN) {
        set_problem(tr("A SIM PIN has 4 to 8 digits."));
        return;
    }
    switch (step_) {
    case Step::Pin:
        send(QStringLiteral("UnlockSim"), {entry_, sim_.id});
        break;
    case Step::NewPin:
        new_pin_ = std::move(entry_);
        start(Step::RepeatPin);
        break;
    case Step::RepeatPin:
        if (entry_ != new_pin_) {
            wipe(new_pin_);
            start(Step::NewPin);
            set_problem(tr("The two PINs are different. Choose a new PIN again."));
            return;
        }
        send(QStringLiteral("ResetSimPin"), {puk_, new_pin_, sim_.id});
        break;
    case Step::Puk:
        break;
    }
}

void SimPanel::send(const QString &method, const QList<QVariant> &arguments)
{
    sending_ = true;
    set_problem(QString());
    QDBusMessage msg = telephony_call(method);
    msg.setArguments(arguments);
    const bool puk = sim_.lock == LOCK_PUK;
    auto *watcher =
        new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(msg, ANSWER_TIMEOUT_MS), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this,
            [this, puk](QDBusPendingCallWatcher *self) { on_answer(self, puk); });
}

void SimPanel::on_answer(QDBusPendingCallWatcher *watcher, bool puk)
{
    watcher->deleteLater();
    sending_ = false;
    reset();
    if (watcher->isError()) {
        shell::log_line(QStringLiteral("PARDUSM-LOCK SIM not unlocked: %1").arg(watcher->error().message()));
        set_problem(puk ? tr("The SIM card did not accept this PUK code.")
                        : tr("The SIM card did not accept this PIN."));
    } else {
        // Until the modem reports its new state
        sim_ = SimLock();
        Q_EMIT sims_changed();
        Q_EMIT close_requested();
    }
    refresh();
}

void SimPanel::set_problem(const QString &text)
{
    problem_ = text;
    update_entry();
}

void SimPanel::update_entry()
{
    keypad_->setEnabled(!sending_);
    switch (step_) {
    case Step::Pin:
        title_label_->setText(tr("PIN of %1").arg(sim_.name));
        break;
    case Step::Puk:
        title_label_->setText(tr("PUK code of %1").arg(sim_.name));
        break;
    case Step::NewPin:
        title_label_->setText(tr("New PIN for %1").arg(sim_.name));
        break;
    case Step::RepeatPin:
        title_label_->setText(tr("Repeat the new PIN"));
        break;
    }

    QStringList lines;
    const bool last = sim_.retries == 1;
    if (sending_)
        lines << tr("Checking…");
    else if (!problem_.isEmpty())
        lines << problem_;
    else if (step_ == Step::Puk)
        lines << tr("Your operator gives you this code.");
    else if (step_ == Step::NewPin)
        lines << tr("4 to 8 digits");
    if (!sending_ && step_ == Step::Pin && last)
        lines << tr("Last attempt. After it only the PUK code helps.");
    else if (!sending_ && step_ == Step::Puk && last)
        lines << tr("Last attempt. After it the SIM card is unusable.");
    else if (!sending_ && (step_ == Step::Pin || step_ == Step::Puk) && sim_.retries > 0)
        lines << tr("Attempts left: %1").arg(sim_.retries);
    hint_label_->setText(lines.join(QLatin1Char('\n')));
    const bool warn = !sending_ && (!problem_.isEmpty() || (last && (step_ == Step::Pin || step_ == Step::Puk)));
    hint_label_->setStyleSheet(warn ? PROBLEM_STYLE : HINT_STYLE);

    // The PUK is copied from a letter and used once: seeing it prevents mistakes
    entry_label_->setText(step_ == Step::Puk ? entry_
                                             : QString(entry_.size(), QChar(0x2022)));
    entry_label_->setAccessibleName(tr("%1 digits entered").arg(entry_.size()));
}
