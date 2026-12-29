// OOM killer priority for launched apps (S1.08). pardusm-kabuk.service runs at a protected
// score that child processes inherit, so apps have to be moved back to a killable one.
#pragma once

#include <string>

namespace shell::oom {

constexpr int APP_SCORE = 200;

// Writes <proc_root>/<pid>/oom_score_adj; raising the score needs no privileges.
bool set_score(long long pid, int score, const std::string &proc_root = "/proc");

}  // namespace shell::oom
