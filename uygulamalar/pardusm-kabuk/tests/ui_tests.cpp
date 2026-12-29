// Headless (QT_QPA_PLATFORM=offscreen) unit tests for Qt 6 Widgets shell surfaces (GL6.02).
// Exercises NotificationManager, QuickSettingsDrawer, StatusBar, NavBar, HomeScreen,
// RecentAppsView, LockScreen, EmergencyPanel, BluetoothPanel, and TsTranslator XML i18n catalog.
#include "common/dbus_contract.h"
#include "common/translator.h"
#include "platform/toplevel_tracker.h"
#include "platform/bluetooth_manager.h"
#include "shell/alert_screen.h"
#include "shell/bluetooth_panel.h"
#include "shell/call_panel.h"
#include "shell/home_screen.h"
#include "shell/lock_screen.h"
#include "shell/nav_bar.h"
#include "shell/notification_manager.h"
#include "shell/notification_popup.h"
#include "shell/quick_settings_drawer.h"
#include "shell/recent_apps_view.h"
#include "shell/sim_panel.h"
#include "shell/status_bar.h"
#include "shell/system_warnings.h"

#include <QApplication>
#include <QDBusArgument>
#include <QDBusMetaType>
#include <QDBusVirtualObject>
#include <QElapsedTimer>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QPainter>
#include <QPixmap>
#include <QPushButton>

#include <cstdio>

namespace {

int failures = 0;

void check_impl(bool cond, const char *expr, int line)
{
    if (!cond) {
        std::fprintf(stderr, "  FAIL (line %d): %s\n", line, expr);
        ++failures;
    }
}

#define CHECK(x) check_impl((x), #x, __LINE__)

// Pictures for people to look at, only when SHELL_SCREENSHOTS names a folder.
void save_screen(QWidget &widget, const QString &name)
{
    const QString folder = qEnvironmentVariable("SHELL_SCREENSHOTS");
    if (!folder.isEmpty())
        CHECK(widget.grab().save(folder + QLatin1Char('/') + name + QStringLiteral(".png")));
}

QPushButton *button_named(const QWidget &owner, const QString &name)
{
    for (QPushButton *btn : owner.findChildren<QPushButton *>()) {
        if (btn->accessibleName() == name)
            return btn;
    }
    return nullptr;
}

void press(QWidget &widget, const QString &keys)
{
    for (const QChar c : keys) {
        const int key = c == QLatin1Char('\n') ? static_cast<int>(Qt::Key_Return) : static_cast<int>(c.unicode());
        QKeyEvent event(QEvent::KeyPress, key, Qt::NoModifier);
        QApplication::sendEvent(&widget, &event);
    }
}

template <typename Condition> bool wait_until(Condition done)
{
    QElapsedTimer clock;
    clock.start();
    while (!done() && clock.elapsed() < 5000)
        QApplication::processEvents(QEventLoop::AllEvents, 20);
    return done();
}

struct BusSim {
    uint lock = 0;
};

QDBusArgument &operator<<(QDBusArgument &out, const BusSim &sim)
{
    out.beginStructure();
    out << QStringLiteral("8990A") << QStringLiteral("SIM 1") << 1U << QStringLiteral("Test") << true << 2 << 0U
        << sim.lock << 3U << true << true;
    out.endStructure();
    return out;
}

const QDBusArgument &operator>>(const QDBusArgument &in, BusSim &)
{
    return in;
}

// Stands in for mobil-telephonyd on the session bus.
class FakeTelephony : public QDBusVirtualObject
{
public:
    uint lock = 2;
    QStringList log;

    static QString long_message() { return QStringLiteral("I am teaching a class ").repeated(4).trimmed(); }
    QString introspect(const QString &) const override { return {}; }
    bool handleMessage(const QDBusMessage &msg, const QDBusConnection &bus) override
    {
        if (msg.member() == QLatin1String("Sims"))
            return bus.send(msg.createReply(QVariant::fromValue(QList<BusSim>{{lock}})));
        if (msg.member() == QLatin1String("ReadyMessages"))
            return bus.send(msg.createReply(QStringList{QStringLiteral("Later & soon"), long_message()}));
        QStringList words{msg.member()};
        for (const QVariant &argument : msg.arguments())
            words << argument.toString();
        log << words.join(QLatin1Char(' '));
        if (words.value(1) == QLatin1String("0000"))
            return bus.send(msg.createErrorReply(QStringLiteral("test.Failed"), QStringLiteral("incorrect password")));
        if (msg.member().contains(QLatin1String("Sim")))
            lock = 0;
        return bus.send(msg.createReply());
    }
};

void test_system_warnings()
{
    SystemWarnings warnings;
    QStringList seen;
    QObject::connect(&warnings, &SystemWarnings::raised,
                     [&seen](SystemWarnings::Kind, const shell::notify::Notification &item) {
                         const bool critical = item.urgency == shell::notify::Urgency::Critical;
                         seen << QString::fromStdString(item.summary) + (critical ? QStringLiteral("!") : QString());
                     });
    QObject::connect(&warnings, &SystemWarnings::cleared, [&seen] { seen << QStringLiteral("-"); });

    warnings.battery_changed(false, 0, 0);  // no battery in this device
    warnings.battery_changed(true, 40, 2);
    CHECK(seen.isEmpty());
    warnings.battery_changed(true, 14.6, 2);
    warnings.battery_changed(true, 14, 2);
    warnings.battery_changed(true, 5, 2);
    warnings.battery_changed(true, 5, 1);
    CHECK(seen == QStringList({QStringLiteral("Battery at 15%"), QStringLiteral("Battery at 5%!"),
                               QStringLiteral("-")}));

    seen.clear();
    constexpr qint64 MIB = 1024 * 1024;
    warnings.storage_changed(2048 * MIB, 65536 * MIB);
    CHECK(seen.isEmpty());
    warnings.storage_changed(1000 * MIB, 65536 * MIB);
    warnings.storage_changed(100 * MIB, 65536 * MIB);
    warnings.storage_changed(500 * MIB, 65536 * MIB);  // better, but still low
    warnings.storage_changed(4096 * MIB, 65536 * MIB);
    CHECK(seen == QStringList({QStringLiteral("Storage is almost full"), QStringLiteral("Storage is full!"),
                               QStringLiteral("-")}));
    // A small disk is not "almost full" all the time
    seen.clear();
    warnings.storage_changed(500 * MIB, 4096 * MIB);
    CHECK(seen.isEmpty());
}

void test_alert_screen()
{
    AlertScreen alert;
    std::uint32_t read = 0;
    QObject::connect(&alert, &AlertScreen::acknowledged, [&read](std::uint32_t id) { read = id; });
    shell::notify::Notification item;
    item.id = 1;
    item.summary = "Acil durum uyarısı";
    item.body = "AFAD: Bölgenizde şiddetli deprem oldu. Binalardan uzak durun, açık alana çıkın.";
    item.timestamp_ms = 1767000000000;
    alert.present(item);
    CHECK(alert.isVisible());
    save_screen(alert, QStringLiteral("alert"));
    // The text is white: nothing light may be behind it
    const QImage picture = alert.grab().toImage();
    CHECK(picture.pixelColor(alert.width() / 2, alert.height() / 2) == picture.pixelColor(2, 2));

    item.id = 2;
    item.summary = "Hayati uyarı";
    for (int i = 0; i < 4; ++i)
        item.body += "\n" + item.body.substr(0, 180);
    alert.present(item);
    CHECK(alert.active_id() == 2);
    save_screen(alert, QStringLiteral("alert-long"));
    for (const QLabel *label : alert.findChildren<QLabel *>())
        CHECK(label->width() <= alert.width());

    auto *close = alert.findChild<QPushButton *>();
    CHECK(close->geometry().bottom() < alert.height());
    close->click();
    CHECK(read == 2);
    CHECK(alert.isVisible() && alert.active_id() == 1);
    alert.remove(1);
    CHECK(!alert.isVisible());
    alert.bring_to_front();
    CHECK(!alert.isVisible());
}

void test_notifications_and_drawer()
{
    NotificationManager manager(false);
    CHECK(manager.popup() != nullptr);
    CHECK(manager.drawer() != nullptr);
    CHECK(!manager.popup()->isVisible());
    CHECK(!manager.drawer()->isVisible());

    const std::uint32_t id1 = manager.receive_notification(
        {0, "Messages", "", "Hello", "Test message", {{"reply", "Reply"}},
         shell::notify::Urgency::Normal, 5000, 100, false});
    CHECK(id1 > 0);
    CHECK(manager.box().count() == 1);
    CHECK(manager.popup()->isVisible());
    CHECK(manager.popup()->active_id() == id1);
    CHECK(!manager.popup()->grab().isNull());

    manager.set_do_not_disturb(true);
    CHECK(!manager.popup()->isVisible());
    const std::uint32_t id2 = manager.receive_notification(
        {0, "Mail", "", "New mail", "", {}, shell::notify::Urgency::Normal, 5000, 200, false});
    CHECK(id2 > id1);
    CHECK(!manager.popup()->isVisible());

    const std::uint32_t id3 = manager.receive_notification(
        {0, "AFAD", "", "Emergency Alert", "Take shelter", {},
         shell::notify::Urgency::Critical, 0, 300, true});
    CHECK(manager.popup()->isVisible());
    CHECK(manager.popup()->active_id() == id3);

    // A warning covers the screen, stays when the phone is locked and leaves when it was read
    const std::uint32_t id4 = manager.receive_notification(
        {0, "Phone", "", "Emergency alert", "Earthquake", {},
         shell::notify::Urgency::Critical, -1, 400, false, true});
    CHECK(manager.alert()->isVisible());
    CHECK(manager.alert()->active_id() == id4);
    CHECK(manager.popup()->active_id() == id3);
    manager.set_locked(true);
    CHECK(manager.alert()->isVisible());
    manager.set_locked(false);
    manager.alert()->findChild<QPushButton *>()->click();
    CHECK(!manager.alert()->isVisible());
    CHECK(!manager.box().find(id4));

    // A warning about the battery is replaced when it gets worse and leaves with the charger
    const std::size_t before = manager.box().count();
    manager.warnings()->battery_changed(true, 15, 2);
    CHECK(manager.box().count() == before + 1);
    manager.warnings()->battery_changed(true, 5, 2);
    CHECK(manager.box().count() == before + 1);
    CHECK(manager.popup()->visible_summary().contains(QStringLiteral("5%")));
    manager.warnings()->battery_changed(true, 5, 1);
    CHECK(manager.box().count() == before);

    manager.open_drawer();
    CHECK(manager.drawer()->isVisible());
    CHECK(!manager.popup()->isVisible());
    CHECK(!manager.drawer()->grab().isNull());

    const auto buttons = manager.drawer()->findChildren<QPushButton *>();
    CHECK(buttons.size() >= 8);
    for (const QPushButton *btn : buttons)
        CHECK(!btn->accessibleName().isEmpty());

    manager.clear_all(false);
    CHECK(manager.box().count() == 1);
    CHECK(manager.box().find(id3).has_value());

    manager.close_notification(id3, 2);
    CHECK(manager.box().count() == 0);

    manager.close_drawer();
    CHECK(!manager.drawer()->isVisible());

    manager.set_do_not_disturb(false);
    manager.set_locked(true);
    CHECK(manager.is_locked());
    CHECK(!manager.drawer()->sensitive_controls_enabled());
    manager.receive_notification(
        {0, "Messages", "", "Secret Code 1234", "Private body", {},
         shell::notify::Urgency::Normal, 5000, 400, false});
    CHECK(manager.popup()->visible_summary() == QStringLiteral("New notification"));
    manager.receive_notification(
        {0, "AFAD", "", "Earthquake Alert", "Drop, cover, hold", {},
         shell::notify::Urgency::Critical, 0, 500, true});
    CHECK(manager.popup()->visible_summary() == QStringLiteral("Earthquake Alert"));
    manager.set_locked(false);
    CHECK(manager.drawer()->sensitive_controls_enabled());
}

void test_status_panel_and_nav_bar()
{
    StatusBar panel;
    CHECK(!panel.accessibleName().isEmpty());
    panel.resize(390, StatusBar::HEIGHT);
    panel.set_notification_state(3, false);
    CHECK(panel.notification_count() == 3);
    CHECK(!panel.do_not_disturb());
    CHECK(!panel.grab().isNull());

    panel.set_notification_state(120, true);
    CHECK(panel.notification_count() == 120);
    CHECK(panel.do_not_disturb());
    CHECK(!panel.grab().isNull());

    ToplevelTracker tracker;
    NavBar nav(&tracker);
    nav.resize(390, NavBar::HEIGHT);
    CHECK(!nav.accessibleName().isEmpty());
    CHECK(!nav.grab().isNull());
}

void test_home_screen_adaptive_layout()
{
    ToplevelTracker tracker;
    HomeScreen home(&tracker);
    const auto *search = home.findChild<QLineEdit *>();
    CHECK(search != nullptr);
    if (search)
        CHECK(search->focusPolicy() == Qt::ClickFocus);

    CHECK(home.minimumSizeHint().width() <= 360);
    home.resize(360, 664);
    CHECK(home.width() == 360);
    CHECK(!home.grab().isNull());
    home.resize(390, 844);
    CHECK(!home.grab().isNull());
    home.resize(1920, 1080);
    CHECK(!home.grab().isNull());
}

void test_recent_apps_view()
{
    RecentAppsView recents(nullptr, false);
    CHECK(!recents.accessibleName().isEmpty());
    CHECK(recents.card_count() == 0);
    CHECK(!recents.grab().isNull());

    shell::core::WindowList list;
    list.update(10, "org.gnome.Calls", "Calls", false, false);
    list.update(20, "io.github.arke0nexus.mobil.Center", "Center", true, false);
    recents.model().set_pinned(10, true);
    recents.refresh_from_list(list);
    CHECK(recents.card_count() == 2);
    CHECK(!recents.grab().isNull());

    const auto buttons = recents.findChildren<QPushButton *>();
    CHECK(buttons.size() >= 6);
    for (const QPushButton *btn : buttons)
        CHECK(!btn->accessibleName().isEmpty());

    recents.resize(360, 720);
    recents.Open();
    CHECK(recents.isVisible());
    // Two cards side by side have to fit the narrowest phone.
    const auto cards = recents.findChildren<RecentCard *>();
    CHECK(cards.size() >= 2);
    for (const RecentCard *card : cards) {
        const int left = card->mapTo(&recents, QPoint(0, 0)).x();
        CHECK(left >= 0 && left + card->width() <= recents.width());
    }
    recents.Close();
    CHECK(!recents.isVisible());
}

void test_lock_screen_emergency_panel()
{
    LockScreen lock;
    lock.lock_now();
    CHECK(lock.is_locked());
    CHECK(!lock.is_emergency_active());
    CHECK(!lock.grab().isNull());

    lock.set_emergency_mode(true);
    CHECK(lock.is_locked());
    CHECK(lock.is_emergency_active());
    CHECK(!lock.grab().isNull());

    const auto buttons = lock.findChildren<QPushButton *>();
    CHECK(buttons.size() >= 3);
    for (const QPushButton *btn : buttons)
        CHECK(!btn->accessibleName().isEmpty());

    lock.set_emergency_mode(false);
    CHECK(lock.is_locked());
    CHECK(!lock.is_emergency_active());

    lock.set_camera_mode(true);
    CHECK(lock.is_locked());
    CHECK(lock.is_camera_active());
    CHECK(!lock.grab().isNull());
    lock.set_camera_mode(false);
    CHECK(!lock.is_camera_active());
}

void test_lock_screen_call_card()
{
    LockScreen lock;
    lock.resize(360, 720);
    lock.lock_now();
    auto *card = lock.findChild<CallPanel *>();
    CHECK(card != nullptr);
    CHECK(!card->isVisible());
    const auto visible = [card](const QString &name) {
        for (const QPushButton *btn : card->findChildren<QPushButton *>()) {
            if (btn->accessibleName() == name)
                return btn->isVisible();
        }
        return false;
    };

    const auto says = [card](const QString &text) {
        for (const QLabel *label : card->findChildren<QLabel *>()) {
            if (label->text().contains(text))
                return true;
        }
        return false;
    };

    lock.set_camera_mode(true);
    card->show_call(QStringLiteral("incoming"), QStringLiteral("0555 000 00 00"), QStringLiteral("Test"), true, 0,
                    QStringLiteral("SIM 2"));
    CHECK(says(QStringLiteral("SIM 2")));
    CHECK(card->isVisible());
    CHECK(!lock.is_camera_active());
    CHECK(visible(QStringLiteral("Answer")));
    CHECK(visible(QStringLiteral("Decline")));
    CHECK(!visible(QStringLiteral("Unlock phone")));
    CHECK(!lock.grab().isNull());

    card->show_call(QStringLiteral("active"), QStringLiteral("0555 000 00 00"), QStringLiteral("Test"), true, 0,
                    QString());
    CHECK(!says(QStringLiteral("SIM")));
    CHECK(!visible(QStringLiteral("Answer")));
    CHECK(visible(QStringLiteral("Hang up")));
    for (QPushButton *btn : card->findChildren<QPushButton *>()) {
        if (btn->accessibleName() == QStringLiteral("Unlock phone"))
            btn->click();
    }
    CHECK(card->is_compact());
    CHECK(visible(QStringLiteral("Hang up")));
    CHECK(lock.is_locked());
    CHECK(!lock.grab().isNull());

    card->show_call(QStringLiteral("none"), QString(), QString(), false, 0, QString());
    CHECK(!card->isVisible());
    CHECK(!card->is_compact());
}

bool says(const QWidget &owner, const QString &text)
{
    for (const QLabel *label : owner.findChildren<QLabel *>()) {
        if (label->isVisible() && label->text().contains(text))
            return true;
    }
    return false;
}

void click(const QWidget &owner, const QString &name)
{
    QPushButton *button = button_named(owner, name);
    CHECK(button != nullptr && button->isVisible());
    if (button)
        button->click();
}

bool shows(const QWidget &owner, const QString &name)
{
    const QPushButton *button = button_named(owner, name);
    return button != nullptr && button->isVisible();
}

// Nothing may be pushed over the edge of the smallest screens.
bool fits_phone(const QWidget &screen, int height)
{
    QApplication::processEvents();
    const QSize needed = screen.minimumSizeHint();
    if (needed.width() > 360 || needed.height() > height)
        std::fprintf(stderr, "  needs %dx%d\n", needed.width(), needed.height());
    return needed.width() <= 360 && needed.height() <= height;
}

const QString SIM_BUTTON = QStringLiteral("SIM locked: enter the code");

void test_decline_with_a_message()
{
    LockScreen lock;
    lock.resize(360, 640);
    lock.lock_now();
    auto *card = lock.findChild<CallPanel *>();
    const auto ring = [card](const QString &number) {
        card->show_call(QStringLiteral("incoming"), number, QStringLiteral("Test"), true, 0, QString());
    };
    CHECK(fits_phone(lock, 640));
    const QString decline = QStringLiteral("Decline with a message");
    // Hidden callers and emergency services cannot be written to
    ring(QString());
    CHECK(!shows(*card, decline));
    ring(QStringLiteral("112"));
    CHECK(!shows(*card, decline));

    ring(QStringLiteral("+905550000000"));
    click(*card, decline);
    CHECK(!shows(*card, QStringLiteral("Answer")));
    CHECK(shows(*card, QStringLiteral("I'm on my way.")));
    CHECK(fits_phone(lock, 640));
    // The same call is reported again, for example when the network changes
    ring(QStringLiteral("+905550000000"));
    CHECK(shows(*card, QStringLiteral("I'm on my way.")));
    click(*card, QStringLiteral("Back"));
    CHECK(shows(*card, QStringLiteral("Answer")));

    // Another caller must not get the message
    click(*card, decline);
    ring(QStringLiteral("+905550000001"));
    CHECK(shows(*card, QStringLiteral("Answer")));
    CHECK(!shows(*card, QStringLiteral("I'm on my way.")));
}

void test_lock_screen_sim_code()
{
    LockScreen lock;
    lock.resize(360, 720);
    lock.lock_now();
    auto *panel = lock.findChild<SimPanel *>();
    CHECK(!shows(lock, SIM_BUTTON));
    lock.set_sim_mode(true);
    CHECK(!lock.is_sim_active());

    panel->show_sims({{QStringLiteral("A"), QStringLiteral("SIM 1"), 4, 10},
                      {QStringLiteral("B"), QStringLiteral("SIM 2"), 2, 3}});
    // Only offered: whoever types the phone PIN must not be moved to another keypad
    CHECK(!lock.is_sim_active());
    CHECK(fits_phone(lock, 720));
    click(lock, SIM_BUTTON);
    CHECK(lock.is_sim_active());
    CHECK(lock.is_locked());
    CHECK(says(*panel, QStringLiteral("PIN of SIM 2")));
    CHECK(says(*panel, QStringLiteral("Attempts left: 3")));
    press(lock, QStringLiteral("12\n"));
    CHECK(says(*panel, QStringLiteral("4 to 8 digits")));
    CHECK(says(*panel, QString(2, QChar(0x2022))));

    lock.findChild<CallPanel *>()->show_call(QStringLiteral("incoming"), QString(), QStringLiteral("Test"), true, 0,
                                             QString());
    CHECK(!lock.is_sim_active());
    lock.findChild<CallPanel *>()->show_call(QStringLiteral("none"), QString(), QString(), false, 0, QString());

    panel->show_sims({{QStringLiteral("A"), QStringLiteral("SIM 1"), 4, 1}});
    click(lock, SIM_BUTTON);
    CHECK(says(*panel, QStringLiteral("PUK code of SIM 1")));
    CHECK(says(*panel, QStringLiteral("unusable")));
    CHECK(fits_phone(lock, 720));
    press(lock, QStringLiteral("1234\n"));
    CHECK(says(*panel, QStringLiteral("has 8 digits")));
    press(lock, QStringLiteral("56789\n"));
    CHECK(says(*panel, QStringLiteral("New PIN for SIM 1")));
    press(lock, QStringLiteral("4321\n"));
    CHECK(says(*panel, QStringLiteral("Repeat the new PIN")));
    press(lock, QStringLiteral("1111\n"));
    CHECK(says(*panel, QStringLiteral("are different")));
    CHECK(says(*panel, QStringLiteral("New PIN for SIM 1")));

    panel->show_sims({{QStringLiteral("A"), QStringLiteral("SIM 1"), 0, 0}});
    CHECK(!lock.is_sim_active());
    CHECK(!shows(lock, SIM_BUTTON));
    CHECK(lock.is_locked());
}

void test_lock_screen_talks_to_the_telephony_service()
{
    if (!QDBusConnection::sessionBus().isConnected()) {
        std::printf("  (no session bus: the telephony service is not simulated)\n");
        return;
    }
    qDBusRegisterMetaType<BusSim>();
    qDBusRegisterMetaType<QList<BusSim>>();
    FakeTelephony fake;
    QDBusConnection bus = QDBusConnection::connectToBus(QDBusConnection::SessionBus, QStringLiteral("telephony"));
    CHECK(bus.registerVirtualObject(shell::dbus::TELEPHONY_PATH, &fake));
    CHECK(bus.registerService(shell::dbus::TELEPHONY_SERVICE));
    const auto signal = [&bus](const QString &name, const QVariantList &arguments) {
        QDBusMessage msg =
            QDBusMessage::createSignal(shell::dbus::TELEPHONY_PATH, shell::dbus::TELEPHONY_SERVICE, name);
        msg.setArguments(arguments);
        CHECK(bus.send(msg));
    };

    LockScreen lock;
    lock.resize(360, 720);
    lock.lock_now();
    CHECK(wait_until([&lock] { return shows(lock, SIM_BUTTON); }));
    click(lock, SIM_BUTTON);
    press(lock, QStringLiteral("0000\n"));
    CHECK(wait_until([&lock] { return says(lock, QStringLiteral("did not accept this PIN")); }));
    CHECK(lock.is_sim_active());
    press(lock, QStringLiteral("1234\n"));
    CHECK(wait_until([&lock] { return !lock.is_sim_active(); }));
    CHECK(fake.log.contains(QStringLiteral("UnlockSim 1234 8990A")));
    CHECK(lock.is_locked());

    fake.lock = 4;
    signal(QStringLiteral("NetworkChanged"), {});
    CHECK(wait_until([&lock] { return shows(lock, SIM_BUTTON); }));
    click(lock, SIM_BUTTON);
    press(lock, QStringLiteral("12345678\n4321\n4321\n"));
    CHECK(wait_until([&lock] { return !lock.is_sim_active(); }));
    CHECK(fake.log.contains(QStringLiteral("ResetSimPin 12345678 4321 8990A")));

    signal(QStringLiteral("CallChanged"),
           {QStringLiteral("incoming"), QStringLiteral("+905550000000"), QStringLiteral("Test"), true, 0U, QString()});
    CHECK(wait_until([&lock] { return shows(lock, QStringLiteral("Decline with a message")); }));
    click(lock, QStringLiteral("Decline with a message"));
    // The user's own texts, and the original ones that the service did not replace
    CHECK(wait_until([&lock] { return shows(lock, QStringLiteral("Later & soon")); }));
    CHECK(!shows(lock, QStringLiteral("I'm on my way.")));
    CHECK(shows(lock, QStringLiteral("I'm in a meeting.")));
    CHECK(fits_phone(lock, 720));
    save_screen(lock, QStringLiteral("call-own-messages"));
    click(lock, FakeTelephony::long_message());
    CHECK(wait_until([&fake] { return fake.log.contains(QStringLiteral("DeclineWith ") + fake.long_message()); }));
    QDBusConnection::disconnectFromBus(QStringLiteral("telephony"));
}

// What someone sees after unlocking: the panel, the home screen or an app list, and the bar below
void save_phone(QWidget &middle, ToplevelTracker &tracker, const QString &name)
{
    constexpr int WIDTH = 360;
    constexpr int HEIGHT = 720;
    StatusBar panel;
    panel.resize(WIDTH, StatusBar::HEIGHT);
    panel.set_notification_state(2, false);
    NavBar nav(&tracker);
    nav.resize(WIDTH, NavBar::HEIGHT);
    middle.resize(WIDTH, HEIGHT - StatusBar::HEIGHT - NavBar::HEIGHT);
    QPixmap picture(WIDTH, HEIGHT);
    QPainter painter(&picture);
    painter.drawPixmap(0, StatusBar::HEIGHT, middle.grab());
    painter.drawPixmap(0, 0, panel.grab());
    painter.drawPixmap(0, HEIGHT - NavBar::HEIGHT, nav.grab());
    painter.end();
    const QString folder = qEnvironmentVariable("SHELL_SCREENSHOTS");
    CHECK(picture.save(folder + QLatin1Char('/') + name + QStringLiteral(".png")));
}

void save_unlocked_screens()
{
    ToplevelTracker tracker;
    HomeScreen home(&tracker);
    save_phone(home, tracker, QStringLiteral("home"));

    RecentAppsView recents(nullptr, false);
    recents.resize(360, 720);
    save_screen(recents, QStringLiteral("recents-empty"));
    shell::core::WindowList list;
    list.update(10, "io.github.arke0nexus.mobil.Phone", "Telefon", false, false);
    list.update(20, "io.github.arke0nexus.mobil.Center", "Sistem Merkezi", true, false);
    recents.refresh_from_list(list);
    save_screen(recents, QStringLiteral("recents"));

    NotificationManager manager(false);
    manager.receive_notification({0, "Telefon", "", "Cevapsız arama", "İpek Örnek", {{"call", "Ara"}},
                                  shell::notify::Urgency::Normal, 5000, 100, false});
    manager.receive_notification({0, "Mesajlar", "", "İpek Örnek", "Saat onda oradayım, belgeleri de getiriyorum.",
                                  {{"reply", "Yanıtla"}}, shell::notify::Urgency::Normal, 5000, 200, false});
    save_screen(*manager.popup(), QStringLiteral("popup"));
    manager.open_drawer();
    manager.drawer()->resize(360, 720);
    save_screen(*manager.drawer(), QStringLiteral("drawer"));
    manager.drawer()->show_settings_page();
    save_screen(*manager.drawer(), QStringLiteral("drawer-settings"));
    manager.drawer()->show_wifi_page(false);
    save_screen(*manager.drawer(), QStringLiteral("drawer-wifi"));
    manager.drawer()->show_bluetooth_page();
    save_screen(*manager.drawer(), QStringLiteral("drawer-bluetooth"));
    manager.close_drawer();
}

// The narrowest supported phone, in Turkish, whose texts are the longer ones.
void save_turkish_screens()
{
    shell::i18n::TsTranslator turkish;
    CHECK(turkish.load_ts(QStringLiteral(":/translations/pardusm_kabuk_tr.ts")));
    QApplication::installTranslator(&turkish);
    const QByteArray locale = qgetenv("LC_ALL");
    qputenv("LC_ALL", "tr_TR.UTF-8");
    for (const int height : {640, 720}) {
        const QString size = QStringLiteral("-%1").arg(height);
        LockScreen lock;
        lock.resize(360, height);
        lock.lock_now();
        auto *panel = lock.findChild<SimPanel *>();
        auto *card = lock.findChild<CallPanel *>();
        panel->show_sims({{QStringLiteral("A"), QStringLiteral("SIM 1"), 2, 3}});
        save_screen(lock, QStringLiteral("lock") + size);
        lock.set_sim_mode(true);
        press(lock, QStringLiteral("123"));
        save_screen(lock, QStringLiteral("sim-pin") + size);
        press(lock, QStringLiteral("\n"));
        save_screen(lock, QStringLiteral("sim-pin-short") + size);
        panel->show_sims({{QStringLiteral("A"), QStringLiteral("SIM 1"), 4, 1}});
        press(lock, QStringLiteral("12345678"));
        save_screen(lock, QStringLiteral("sim-puk") + size);
        press(lock, QStringLiteral("\n1234\n4321\n"));
        CHECK(fits_phone(lock, height));
        save_screen(lock, QStringLiteral("sim-new-pin") + size);
        card->show_call(QStringLiteral("incoming"), QStringLiteral("0555 000 00 00"), QStringLiteral("İpek Örnek"),
                        true, 0, QStringLiteral("SIM 2"));
        save_screen(lock, QStringLiteral("call") + size);
        button_named(*card, turkish.translate("CallPanel", "Decline with a message"))->click();
        CHECK(fits_phone(lock, height));
        save_screen(lock, QStringLiteral("call-messages") + size);
    }
    save_unlocked_screens();
    QApplication::removeTranslator(&turkish);
    qputenv("LC_ALL", locale);
}

void test_bluetooth_page()
{
    // No BlueZ on the test bus: the page must explain why and keep every control labelled.
    QuickSettingsDrawer drawer;
    drawer.resize(390, 720);
    drawer.show();
    CHECK(drawer.bluetooth() != nullptr);
    CHECK(!drawer.bluetooth_page_visible());
    drawer.show_bluetooth_page();
    CHECK(drawer.bluetooth_page_visible());
    auto *panel = drawer.findChild<BluetoothPanel *>();
    CHECK(panel != nullptr);
    if (panel) {
        CHECK(!panel->status_text().isEmpty());
        CHECK(!panel->prompt_visible());
        for (const QPushButton *btn : panel->findChildren<QPushButton *>())
            CHECK(!btn->accessibleName().isEmpty());
    }
    CHECK(!drawer.grab().isNull());

    QKeyEvent esc(QEvent::KeyPress, Qt::Key_Escape, Qt::NoModifier);
    QApplication::sendEvent(&drawer, &esc);
    CHECK(!drawer.bluetooth_page_visible());

    drawer.show_bluetooth_page();
    drawer.set_locked(true);
    CHECK(!drawer.bluetooth_page_visible());
    CHECK(drawer.bluetooth()->locked());
    drawer.show_bluetooth_page();
    CHECK(!drawer.bluetooth_page_visible());
    drawer.set_locked(false);
    drawer.show_bluetooth_page();
    drawer.hide();
    CHECK(!drawer.bluetooth_page_visible());

    drawer.show();
    CHECK(!drawer.settings_page_visible());
    drawer.show_settings_page();
    CHECK(drawer.settings_page_visible());
    drawer.show_wifi_page(true);
    CHECK(drawer.wifi_page_visible());
    CHECK(!drawer.grab().isNull());
    QApplication::sendEvent(&drawer, &esc);
    CHECK(drawer.settings_page_visible());
    drawer.show_camera_page();
    CHECK(drawer.camera_page_visible());
    CHECK(!drawer.grab().isNull());
    QApplication::sendEvent(&drawer, &esc);
    CHECK(!drawer.camera_page_visible());
    QApplication::sendEvent(&drawer, &esc);
    CHECK(!drawer.settings_page_visible());
    drawer.set_locked(true);
    drawer.show_settings_page();
    CHECK(!drawer.settings_page_visible());
    drawer.show_wifi_page(false);
    CHECK(!drawer.wifi_page_visible());
    drawer.set_locked(false);
    drawer.hide();
}

void test_turkish_ts_translator()
{
    shell::i18n::TsTranslator translator;
    CHECK(translator.load_ts(QStringLiteral(":/translations/pardusm_kabuk_tr.ts")));
    CHECK(!translator.isEmpty());
    CHECK(translator.translate("HomeScreen", "Search applications") == QStringLiteral("Uygulama ara"));
    CHECK(translator.translate("LockScreen", "Incorrect PIN") == QStringLiteral("Yanlış PIN"));
    CHECK(translator.translate("EmergencyPanel", "Call 112 Emergency") == QStringLiteral("112 Acil Arama"));
    CHECK(translator.translate("BluetoothPanel", "Search for devices") == QStringLiteral("Cihaz ara"));
}

}  // namespace

int main(int argc, char **argv)
{
    if (qEnvironmentVariableIsEmpty("QT_QPA_PLATFORM"))
        qputenv("QT_QPA_PLATFORM", "offscreen");

    QApplication app(argc, argv);

    struct Scenario {
        const char *name;
        void (*fn)();
    };
    const Scenario scenarios[] = {
        {"system_warnings", test_system_warnings},
        {"alert_screen", test_alert_screen},
        {"notifications_and_drawer", test_notifications_and_drawer},
        {"bluetooth_page", test_bluetooth_page},
        {"status_panel_and_nav_bar", test_status_panel_and_nav_bar},
        {"home_screen_adaptive_layout", test_home_screen_adaptive_layout},
        {"recent_apps_view", test_recent_apps_view},
        {"lock_screen_emergency_panel", test_lock_screen_emergency_panel},
        {"lock_screen_call_card", test_lock_screen_call_card},
        {"decline_with_a_message", test_decline_with_a_message},
        {"lock_screen_sim_code", test_lock_screen_sim_code},
        {"lock_screen_talks_to_the_telephony_service", test_lock_screen_talks_to_the_telephony_service},
        {"turkish_ts_translator", test_turkish_ts_translator},
    };

    int failed = 0;
    for (const auto &sc : scenarios) {
        const int before = failures;
        sc.fn();
        const bool ok = (failures == before);
        failed += ok ? 0 : 1;
        std::printf("  [%s] %s\n", ok ? "PASS" : "FAIL", sc.name);
    }
    if (!qEnvironmentVariableIsEmpty("SHELL_SCREENSHOTS"))
        save_turkish_screens();
    std::printf("UI RESULT: %zu passed, %d failed\n",
                (sizeof(scenarios) / sizeof(scenarios[0])) - static_cast<std::size_t>(failed), failed);
    return failed == 0 ? 0 : 1;
}
