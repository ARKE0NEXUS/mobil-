#include "platform/screen_power.h"

#include "common/log.h"

#include "ext-idle-notify-v1-client-protocol.h"
#include "wlr-output-power-management-unstable-v1-client-protocol.h"

#include <QSocketNotifier>

#include <algorithm>
#include <cerrno>
#include <cstring>
#include <wayland-client.h>

static const wl_registry_listener REGISTRY_LISTENER = {
    &ScreenPower::on_global,
    &ScreenPower::on_global_removed,
};

static const ext_idle_notification_v1_listener IDLE_LISTENER = {
    &ScreenPower::on_idled,
    &ScreenPower::on_resumed,
};

static const zwlr_output_power_v1_listener POWER_LISTENER = {
    &ScreenPower::on_mode,
    &ScreenPower::on_failed,
};

ScreenPower::ScreenPower(QObject *parent) : QObject(parent)
{
    display_ = wl_display_connect(nullptr);
    if (!display_)
        return;
    registry_ = wl_display_get_registry(display_);
    wl_registry_add_listener(registry_, &REGISTRY_LISTENER, this);
    wl_display_roundtrip(display_);
    // The outputs may have been announced before the manager
    for (Output &output : outputs_)
        control(output);
    wl_display_roundtrip(display_);
    notifier_ = new QSocketNotifier(wl_display_get_fd(display_), QSocketNotifier::Read, this);
    connect(notifier_, &QSocketNotifier::activated, this, &ScreenPower::read_events);
}

ScreenPower::~ScreenPower()
{
    if (!display_)
        return;
    for (auto *notification : notifications_) {
        if (notification)
            ext_idle_notification_v1_destroy(notification);
    }
    for (Output &output : outputs_)
        release(output);
    if (idle_manager_)
        ext_idle_notifier_v1_destroy(idle_manager_);
    if (power_manager_)
        zwlr_output_power_manager_v1_destroy(power_manager_);
    if (seat_)
        wl_seat_destroy(seat_);
    wl_registry_destroy(registry_);
    wl_display_flush(display_);
    wl_display_disconnect(display_);
}

void ScreenPower::set_timeouts(int short_ms, int long_ms)
{
    if (!is_available())
        return;
    const std::array<int, 2> timeouts{short_ms, long_ms};
    for (std::size_t i = 0; i < notifications_.size(); ++i) {
        if (notifications_[i])
            ext_idle_notification_v1_destroy(notifications_[i]);
        notifications_[i] = ext_idle_notifier_v1_get_idle_notification(
            idle_manager_, static_cast<std::uint32_t>(timeouts[i]), seat_);
        ext_idle_notification_v1_add_listener(notifications_[i], &IDLE_LISTENER, this);
    }
    flush();
}

void ScreenPower::set_on(bool on)
{
    on_ = on;
    if (!display_)
        return;
    for (const Output &output : outputs_) {
        if (output.power)
            zwlr_output_power_v1_set_mode(output.power,
                                          on ? ZWLR_OUTPUT_POWER_V1_MODE_ON : ZWLR_OUTPUT_POWER_V1_MODE_OFF);
    }
    flush();
}

void ScreenPower::control(Output &output)
{
    if (output.power || !power_manager_)
        return;
    output.power = zwlr_output_power_manager_v1_get_output_power(power_manager_, output.output);
    zwlr_output_power_v1_add_listener(output.power, &POWER_LISTENER, this);
    if (!on_)
        zwlr_output_power_v1_set_mode(output.power, ZWLR_OUTPUT_POWER_V1_MODE_OFF);
}

void ScreenPower::release(Output &output)
{
    if (output.power)
        zwlr_output_power_v1_destroy(output.power);
    output.power = nullptr;
    if (output.output)
        wl_output_destroy(output.output);
    output.output = nullptr;
}

void ScreenPower::on_global(void *data, wl_registry *registry, std::uint32_t name, const char *interface,
                            std::uint32_t)
{
    auto *self = static_cast<ScreenPower *>(data);
    if (std::strcmp(interface, wl_seat_interface.name) == 0 && !self->seat_) {
        self->seat_ = static_cast<wl_seat *>(wl_registry_bind(registry, name, &wl_seat_interface, 1));
    } else if (std::strcmp(interface, ext_idle_notifier_v1_interface.name) == 0 && !self->idle_manager_) {
        self->idle_manager_ = static_cast<ext_idle_notifier_v1 *>(
            wl_registry_bind(registry, name, &ext_idle_notifier_v1_interface, 1));
    } else if (std::strcmp(interface, zwlr_output_power_manager_v1_interface.name) == 0 && !self->power_manager_) {
        self->power_manager_ = static_cast<zwlr_output_power_manager_v1 *>(
            wl_registry_bind(registry, name, &zwlr_output_power_manager_v1_interface, 1));
    } else if (std::strcmp(interface, wl_output_interface.name) == 0) {
        Output output;
        output.name = name;
        output.output = static_cast<wl_output *>(wl_registry_bind(registry, name, &wl_output_interface, 1));
        self->outputs_.push_back(output);
        self->control(self->outputs_.back());
    }
}

void ScreenPower::on_global_removed(void *data, wl_registry *, std::uint32_t name)
{
    auto *self = static_cast<ScreenPower *>(data);
    const auto it = std::find_if(self->outputs_.begin(), self->outputs_.end(),
                                 [name](const Output &output) { return output.name == name; });
    if (it == self->outputs_.end())
        return;
    self->release(*it);
    self->outputs_.erase(it);
}

void ScreenPower::on_idled(void *data, ext_idle_notification_v1 *notification)
{
    auto *self = static_cast<ScreenPower *>(data);
    Q_EMIT self->idled(notification == self->notifications_[1]);
}

void ScreenPower::on_resumed(void *data, ext_idle_notification_v1 *)
{
    Q_EMIT static_cast<ScreenPower *>(data)->resumed();
}

void ScreenPower::on_mode(void *, zwlr_output_power_v1 *, std::uint32_t mode)
{
    shell::log_line(QStringLiteral("PARDUSM-LOCK screen: %1")
                        .arg(mode == ZWLR_OUTPUT_POWER_V1_MODE_ON ? QStringLiteral("on") : QStringLiteral("off")));
}

void ScreenPower::on_failed(void *data, zwlr_output_power_v1 *power)
{
    shell::log_line(QStringLiteral("PARDUSM-LOCK warning: this screen cannot be turned off"));
    for (Output &output : static_cast<ScreenPower *>(data)->outputs_) {
        if (output.power == power)
            output.power = nullptr;
    }
    zwlr_output_power_v1_destroy(power);
}

void ScreenPower::read_events()
{
    if (!display_)
        return;
    while (wl_display_prepare_read(display_) != 0) {
        if (wl_display_dispatch_pending(display_) == -1) {
            lose_connection();
            return;
        }
    }
    if (wl_display_flush(display_) == -1 && errno != EAGAIN) {
        wl_display_cancel_read(display_);
        lose_connection();
        return;
    }
    if (wl_display_read_events(display_) == -1 || wl_display_dispatch_pending(display_) == -1)
        lose_connection();
}

void ScreenPower::flush()
{
    if (wl_display_flush(display_) == -1 && errno != EAGAIN)
        shell::log_line(QStringLiteral("PARDUSM-LOCK warning: Wayland flush failed"));
}

void ScreenPower::lose_connection()
{
    // The compositor is gone and this program ends with it
    shell::log_line(QStringLiteral("PARDUSM-LOCK warning: Wayland connection lost"));
    notifier_->setEnabled(false);
}
