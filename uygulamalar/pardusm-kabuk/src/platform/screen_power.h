// Asks the compositor how long nobody has touched the phone (ext-idle-notify-v1) and turns
// the screens off and on (wlr-output-power-management-unstable-v1).
#pragma once

#include <QObject>

#include <array>
#include <cstdint>
#include <vector>

class QSocketNotifier;
struct ext_idle_notification_v1;
struct ext_idle_notifier_v1;
struct wl_display;
struct wl_output;
struct wl_registry;
struct wl_seat;
struct zwlr_output_power_manager_v1;
struct zwlr_output_power_v1;

class ScreenPower : public QObject
{
    Q_OBJECT

public:
    explicit ScreenPower(QObject *parent = nullptr);
    ~ScreenPower() override;

    // False when the compositor lacks one of the protocols, e.g. on a desktop.
    bool is_available() const { return display_ && idle_manager_ && power_manager_ && seat_; }
    // Counts from now on.
    void set_timeouts(int short_ms, int long_ms);
    void set_on(bool on);

    // Wayland callbacks
    static void on_global(void *data, wl_registry *registry, std::uint32_t name, const char *interface,
                          std::uint32_t version);
    static void on_global_removed(void *data, wl_registry *registry, std::uint32_t name);
    static void on_idled(void *data, ext_idle_notification_v1 *notification);
    static void on_resumed(void *data, ext_idle_notification_v1 *notification);
    static void on_mode(void *data, zwlr_output_power_v1 *power, std::uint32_t mode);
    static void on_failed(void *data, zwlr_output_power_v1 *power);

Q_SIGNALS:
    void idled(bool long_time);
    void resumed();

private:
    struct Output {
        std::uint32_t name = 0;
        wl_output *output = nullptr;
        zwlr_output_power_v1 *power = nullptr;
    };

    void control(Output &output);
    void release(Output &output);
    void read_events();
    void flush();
    void lose_connection();

    wl_display *display_ = nullptr;
    wl_registry *registry_ = nullptr;
    wl_seat *seat_ = nullptr;
    ext_idle_notifier_v1 *idle_manager_ = nullptr;
    zwlr_output_power_manager_v1 *power_manager_ = nullptr;
    // After a short and after a long time
    std::array<ext_idle_notification_v1 *, 2> notifications_{};
    std::vector<Output> outputs_;
    QSocketNotifier *notifier_ = nullptr;
    bool on_ = true;
};
