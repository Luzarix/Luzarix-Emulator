// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
#include "picture.h"

#include <cstring>

namespace luzarix::video {

namespace {

// One of the two colours of a row, whose samples may lie side by side with the other's.
void copyColour(const uint8_t* from, uint8_t* to, int32_t step, uint32_t count) {
    for (uint32_t at = 0; at < count; ++at) to[static_cast<int64_t>(at) * step] = from[2 * at];
}

}  // namespace

void copyPicture(const uint8_t* nv12, uint32_t width, uint32_t height, const C2PlanarLayout& layout,
                 uint8_t* const* planes) {
    const C2PlaneInfo& luma = layout.planes[C2PlanarLayout::PLANE_Y];
    const C2PlaneInfo& u = layout.planes[C2PlanarLayout::PLANE_U];
    const C2PlaneInfo& v = layout.planes[C2PlanarLayout::PLANE_V];
    uint8_t* const toLuma = planes[C2PlanarLayout::PLANE_Y];
    uint8_t* const toU = planes[C2PlanarLayout::PLANE_U];
    uint8_t* const toV = planes[C2PlanarLayout::PLANE_V];
    for (uint32_t row = 0; row < height; ++row) {
        memcpy(toLuma + static_cast<int64_t>(row) * luma.rowInc, nv12 + static_cast<size_t>(row) * width, width);
    }
    const uint8_t* const colours = nv12 + static_cast<size_t>(width) * height;
    const bool same = u.colInc == 2 && v.colInc == 2 && toV == toU + 1 && u.rowInc == v.rowInc;
    for (uint32_t row = 0; row < height / 2; ++row) {
        const uint8_t* const from = colours + static_cast<size_t>(row) * width;
        uint8_t* const rowU = toU + static_cast<int64_t>(row) * u.rowInc;
        if (same) {
            memcpy(rowU, from, width);
            continue;
        }
        copyColour(from, rowU, u.colInc, width / 2);
        copyColour(from + 1, toV + static_cast<int64_t>(row) * v.rowInc, v.colInc, width / 2);
    }
}

}  // namespace luzarix::video
