// When the screen is dimmed, turned off and turned on again (K2.07).
#pragma once

namespace shell::idle {

enum class Screen {
    On,
    Dimmed,
    Off,
};

class ScreenRules
{
public:
    // Without a power key any touch has to wake the phone.
    explicit ScreenRules(bool has_power_key) : has_power_key_(has_power_key) {}

    Screen state() const { return state_; }

    // Each returns the state the screen should have now.
    Screen idle_for_short();
    // `needed`: someone has to see the screen without touching it, e.g. while the phone rings.
    Screen idle_for_long(bool needed);
    Screen activity();
    Screen power_key();
    // A call or a warning came in.
    Screen wake();

private:
    bool has_power_key_;
    Screen state_ = Screen::On;
};

}  // namespace shell::idle
