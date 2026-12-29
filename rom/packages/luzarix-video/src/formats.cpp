// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
#include "formats.h"

#include <sstream>

namespace luzarix::video {

namespace {

// Levels follow one another in Android's list, from the lowest to the highest the host decodes.
std::vector<uint32_t> range(uint32_t first, uint32_t last) {
    std::vector<uint32_t> levels;
    for (uint32_t at = first; at <= last; ++at) levels.push_back(at);
    return levels;
}

}  // namespace

const std::vector<Format>& formats() {
    // H.264 and HEVC keep up to 16 pictures to put them in order; the others give each at once, and a few are on the way.
    static const std::vector<Format> all = {
        {1, "avc", "c2.luzarix.avc.decoder", "video/avc", true, 18,
         {C2Config::PROFILE_AVC_CONSTRAINED_BASELINE, C2Config::PROFILE_AVC_BASELINE, C2Config::PROFILE_AVC_MAIN,
          C2Config::PROFILE_AVC_HIGH, C2Config::PROFILE_AVC_PROGRESSIVE_HIGH, C2Config::PROFILE_AVC_CONSTRAINED_HIGH},
         range(C2Config::LEVEL_AVC_1, C2Config::LEVEL_AVC_5_2)},
        {2, "hevc", "c2.luzarix.hevc.decoder", "video/hevc", true, 18,
         {C2Config::PROFILE_HEVC_MAIN, C2Config::PROFILE_HEVC_MAIN_STILL},
         range(C2Config::LEVEL_HEVC_MAIN_1, C2Config::LEVEL_HEVC_MAIN_5_2)},
        {3, "vp9", "c2.luzarix.vp9.decoder", "video/x-vnd.on2.vp9", false, 4,
         {C2Config::PROFILE_VP9_0},
         range(C2Config::LEVEL_VP9_1, C2Config::LEVEL_VP9_5_2)},
        {4, "av1", "c2.luzarix.av1.decoder", "video/av01", false, 4,
         {C2Config::PROFILE_AV1_0},
         range(C2Config::LEVEL_AV1_2, C2Config::LEVEL_AV1_5_3)},
    };
    return all;
}

std::vector<const Format*> offered(const std::string& keys) {
    std::vector<const Format*> found;
    std::istringstream list(keys);
    for (std::string key; std::getline(list, key, ',');) {
        for (const Format& format : formats()) {
            if (key == format.key) found.push_back(&format);
        }
    }
    return found;
}

}  // namespace luzarix::video
