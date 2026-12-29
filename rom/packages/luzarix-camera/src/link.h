// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The connection to the device runtime on the host, `luzarix-camera/1`: vsock port 9903, the host connects.
//
// Every number is a little-endian u32.
//   guest -> host   {told, value}: kHello {1}, then what changes: kOpened, kClosed, kNext {camera}
//   host  -> guest  {'LCAM', camera, width, height}, then width * height * 3 / 2 bytes of NV12;
//                   width 0: no picture for this camera, the guest draws its own
// The host sends one picture after kOpened and one after each kNext, whenever it has one: a slow guest gets fewer
// pictures, never old ones.
#pragma once

#include <cstdint>

#include "feed.h"

namespace luzcam {

enum class Told : uint32_t { kHello = 1, kOpened = 2, kClosed = 3, kNext = 4 };

constexpr uint32_t kProtocol = 1;
constexpr uint32_t kPort = 9903;
constexpr uint32_t kMagic = 0x4d41434c;  // "LCAM"
constexpr uint32_t kMaxSide = 4096;
constexpr size_t kMaxPicture = 8 * 1024 * 1024;

// Tells the host, if one is connected. Never waits.
void Tell(Told told, Camera camera);

// Serves one connected host until the connection ends or breaks the protocol; then every feed is cleared.
void Serve(int connection);

// Listens on vsock for the life of the process.
void Listen();

}  // namespace luzcam
