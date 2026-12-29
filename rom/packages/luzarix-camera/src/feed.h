// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The newest picture of each camera, on its way from the host (link.cpp) to the camera HAL (media.cpp).
#pragma once

#include <cstddef>
#include <cstdint>
#include <mutex>
#include <vector>

namespace luzcam {

// The numbers of the protocol with the host.
enum class Camera : uint32_t { kBack = 0, kFront = 1 };
constexpr uint32_t kCameras = 2;

// NV12 without padding: the brightness plane, then the colour plane.
struct Picture {
    int32_t width = 0;
    int32_t height = 0;
    std::vector<uint8_t> bytes;
};

constexpr size_t Nv12Size(int32_t width, int32_t height) {
    return static_cast<size_t>(width) * static_cast<size_t>(height) * 3 / 2;
}

// Every method may be called from any thread.
class Feed {
public:
    static Feed& Of(Camera camera);

    explicit Feed(Camera camera) : camera_(camera) {}

    // The HAL opened / closed this camera. It opens the next session before it closes the last one.
    void Open();
    void Close();
    bool IsOpen();

    // The host's picture that arrived since the last call, swapped into `picture`, and the host is asked for the next.
    bool Take(Picture* picture);
    // The host sends this camera's pictures (also a still one, which arrives only once).
    bool IsHosted();

    // A picture arrived; `picture` gets a used buffer back.
    void Put(Picture* picture);
    // The host has no picture (any more).
    void Clear();

private:
    const Camera camera_;
    std::mutex mutex_;
    Picture arrived_;
    int sessions_ = 0;
    bool fresh_ = false;
    bool hosted_ = false;
};

// The picture of a camera nobody feeds: moving, so that a preview that stands still is a fault somebody sees.
void DrawTestPicture(int64_t time_us, Picture* picture);

}  // namespace luzcam
