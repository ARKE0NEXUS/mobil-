// Call card on the lock screen: answer, decline or end a call without unlocking,
// and place emergency calls. Everything goes through the telephony service.
#pragma once

#include <QFrame>

class QLabel;
class QPushButton;

class CallPanel : public QFrame
{
    Q_OBJECT

public:
    explicit CallPanel(QWidget *parent = nullptr);

    bool has_call() const { return has_call_; }
    // Only the end button is left, so that the PIN pad fits next to it.
    bool is_compact() const { return compact_; }

Q_SIGNALS:
    // A call started, changed or ended.
    void call_changed(bool has_call);

public Q_SLOTS:
    // Signature of the service's CallChanged signal. The SIM is empty unless several are in use.
    void show_call(const QString &state, const QString &number, const QString &name, bool incoming, uint seconds,
                   const QString &sim);

private:
    void ask_current_call();
    void send(const QString &method);
    void update_lines();

    QLabel *name_label_ = nullptr;
    QLabel *number_label_ = nullptr;
    QLabel *state_label_ = nullptr;
    QPushButton *answer_button_ = nullptr;
    QPushButton *end_button_ = nullptr;
    QPushButton *unlock_button_ = nullptr;
    bool has_call_ = false;
    bool rings_ = false;
    bool compact_ = false;
};
