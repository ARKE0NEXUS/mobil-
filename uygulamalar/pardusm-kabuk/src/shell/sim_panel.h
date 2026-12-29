// SIM PIN and PUK entry on the lock screen (K2.06). It has its own keypad and buffer: the
// PIN of the phone must never reach the SIM card, where every wrong one costs an attempt.
#pragma once

#include <QFrame>
#include <QString>
#include <QVector>

class KeypadButton;
class QDBusPendingCallWatcher;
class QLabel;
class QPushButton;
class QWidget;

struct SimLock {
    QString id;
    QString name;
    uint lock = 0;  // MMModemLock
    uint retries = 0;
};

class SimPanel : public QFrame
{
    Q_OBJECT

public:
    explicit SimPanel(QWidget *parent = nullptr);
    ~SimPanel() override;

    // A SIM card waits for a code that can be entered here.
    bool has_locked_sim() const { return !sim_.id.isEmpty(); }
    void show_sims(const QVector<SimLock> &sims);
    // Forgets what was typed.
    void reset();

    void append_digit(QChar digit);
    void backspace();
    void submit();

Q_SIGNALS:
    void sims_changed();
    void close_requested();

public Q_SLOTS:
    // Asks the telephony service which cards are locked.
    void refresh();

private:
    enum class Step { Pin, Puk, NewPin, RepeatPin };

    Step first_step() const;
    void start(Step step);
    void send(const QString &method, const QList<QVariant> &arguments);
    void on_answer(QDBusPendingCallWatcher *watcher, bool puk);
    void set_problem(const QString &text);
    void update_entry();

    SimLock sim_;
    Step step_ = Step::Pin;
    QString entry_;
    QString puk_;
    QString new_pin_;
    QString problem_;
    bool sending_ = false;
    QDBusPendingCallWatcher *question_ = nullptr;  // While the service is asked for the cards
    bool ask_again_ = false;

    QLabel *title_label_ = nullptr;
    QLabel *hint_label_ = nullptr;
    QLabel *entry_label_ = nullptr;
    QWidget *keypad_ = nullptr;
    QPushButton *back_button_ = nullptr;
};
