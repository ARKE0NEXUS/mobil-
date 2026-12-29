#include "core/screen_rules.h"

namespace shell::idle {

Screen ScreenRules::idle_for_short()
{
    if (state_ == Screen::On)
        state_ = Screen::Dimmed;
    return state_;
}

Screen ScreenRules::idle_for_long(bool needed)
{
    if (!needed)
        state_ = Screen::Off;
    return state_;
}

Screen ScreenRules::activity()
{
    // A touch in the pocket must not wake the phone
    if (state_ != Screen::Off || !has_power_key_)
        state_ = Screen::On;
    return state_;
}

Screen ScreenRules::power_key()
{
    state_ = state_ == Screen::Off ? Screen::On : Screen::Off;
    return state_;
}

Screen ScreenRules::wake()
{
    state_ = Screen::On;
    return state_;
}

}  // namespace shell::idle
