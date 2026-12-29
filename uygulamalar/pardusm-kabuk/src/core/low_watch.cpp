#include "core/low_watch.h"

namespace shell::warn {

void LowWatch::set_limits(double low, double critical, double margin)
{
    low_ = low;
    critical_ = critical;
    margin_ = margin;
}

bool LowWatch::update(double value, bool fine)
{
    const auto below = [this, value](double limit, Level level) {
        return value <= (level_ >= level ? limit + margin_ : limit);
    };
    Level next = Level::None;
    if (!fine && below(critical_, Level::Critical))
        next = Level::Critical;
    else if (!fine && below(low_, Level::Low))
        next = Level::Low;
    const bool changed = next != level_;
    level_ = next;
    return changed;
}

}  // namespace shell::warn
