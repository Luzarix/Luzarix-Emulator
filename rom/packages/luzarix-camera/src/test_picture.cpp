// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Soft colours in squares and a bright disc that goes round: the same from every side, because nobody tells the guest
// how the device is held.
#include <algorithm>
#include <cmath>

#include "feed.h"

namespace luzcam {
namespace {

constexpr int32_t kWidth = 640;
constexpr int32_t kHeight = 480;
constexpr int32_t kSquare = 80;
constexpr int32_t kRadius = 44;
constexpr double kRoundUs = 4e6;
constexpr double kPi = 3.14159265358979323846;

struct Colour {
    uint8_t y, u, v;
};

constexpr Colour kSquares[] = {{92, 150, 112}, {120, 138, 116}, {104, 144, 134}, {134, 124, 120}};
constexpr Colour kDisc = {226, 124, 134};

void Row(int32_t y, int32_t disc_y, int32_t disc_x, Picture* picture) {
    uint8_t* luma = picture->bytes.data() + static_cast<size_t>(y) * kWidth;
    uint8_t* chroma = picture->bytes.data() + static_cast<size_t>(kHeight + y / 2) * kWidth;
    for (int32_t x = 0; x < kWidth; x++) {
        const int32_t dx = x - disc_x, dy = y - disc_y;
        const bool disc = dx * dx + dy * dy < kRadius * kRadius;
        const Colour& colour = disc ? kDisc : kSquares[(x / kSquare + 2 * (y / kSquare) + y / kSquare / 2) % 4];
        luma[x] = colour.y;
        if (y % 2 == 0 && x % 2 == 0) {
            chroma[x] = colour.u;
            chroma[x + 1] = colour.v;
        }
    }
}

}  // namespace

void DrawTestPicture(int64_t time_us, Picture* picture) {
    picture->width = kWidth;
    picture->height = kHeight;
    picture->bytes.resize(Nv12Size(kWidth, kHeight));
    const double angle = 2 * kPi * std::fmod(static_cast<double>(std::max<int64_t>(time_us, 0)), kRoundUs) / kRoundUs;
    const auto disc_x = static_cast<int32_t>(kWidth / 2 + 150 * std::cos(angle));
    const auto disc_y = static_cast<int32_t>(kHeight / 2 + 150 * std::sin(angle));
    for (int32_t y = 0; y < kHeight; y++) {
        Row(y, disc_y, disc_x, picture);
    }
}

}  // namespace luzcam
