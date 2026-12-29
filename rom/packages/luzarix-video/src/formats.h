// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The video formats the host may decode, as Android knows them.
#pragma once

#include <C2Config.h>

#include <cstdint>
#include <string>
#include <vector>

namespace luzarix::video {

// The longest side and the most pixels of a picture: the host refuses larger ones.
constexpr uint32_t kLongestSide = 4096;
constexpr uint32_t kMostPixels = 4096 * 2304;

struct Format {
    uint16_t code;            // in `luzarix-video/1`
    const char* key;          // in the device's boot parameters
    const char* component;
    const char* mediaType;
    bool setupIsNeeded;       // parameter sets that come apart from the pictures belong to the stream
    uint32_t delay;           // pictures the decoder may keep before it gives the first
    std::vector<uint32_t> profiles;
    std::vector<uint32_t> levels;
};

const std::vector<Format>& formats();

// The formats named in `keys` (`avc,hevc`): what the host said it decodes when the device started.
std::vector<const Format*> offered(const std::string& keys);

}  // namespace luzarix::video
