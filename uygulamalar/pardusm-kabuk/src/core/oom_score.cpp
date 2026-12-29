#include "core/oom_score.h"

#include <fstream>

namespace shell::oom {

bool set_score(long long pid, int score, const std::string &proc_root)
{
    if (pid <= 0 || score < -1000 || score > 1000)
        return false;
    // in|out: never create the file when the process is already gone
    std::fstream file(proc_root + "/" + std::to_string(pid) + "/oom_score_adj", std::ios::in | std::ios::out);
    if (!file)
        return false;
    file << score << '\n';
    file.flush();
    return file.good();
}

}  // namespace shell::oom
