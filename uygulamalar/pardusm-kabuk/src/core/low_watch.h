// Decides when a falling value (battery charge, free storage) deserves a warning.
#pragma once

namespace shell::warn {

enum class Level { None, Low, Critical };

class LowWatch
{
public:
    // The value has to rise by `margin` above a limit before that warning can come again.
    LowWatch(double low, double critical, double margin) : low_(low), critical_(critical), margin_(margin) {}

    void set_limits(double low, double critical, double margin);

    // True when the level changed. `fine` ends every warning, e.g. while charging.
    bool update(double value, bool fine = false);
    Level level() const { return level_; }

private:
    double low_;
    double critical_;
    double margin_;
    Level level_ = Level::None;
};

}  // namespace shell::warn
