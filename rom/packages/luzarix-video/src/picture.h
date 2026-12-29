// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Copying a picture of the host into a buffer of Android.
#pragma once

#include <C2Buffer.h>

#include <cstdint>

namespace luzarix::video {

// Copies NV12 without padding into planes of any 8-bit 4:2:0 layout Android's graphics memory may have.
void copyPicture(const uint8_t* nv12, uint32_t width, uint32_t height, const C2PlanarLayout& layout,
                 uint8_t* const* planes);

}  // namespace luzarix::video
