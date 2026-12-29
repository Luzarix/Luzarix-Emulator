// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
#include "feed.h"

#include <utility>

#include "link.h"

namespace luzcam {

Feed& Feed::Of(Camera camera) {
    // Never destroyed: the link's thread uses them until the process ends.
    static Feed* const feeds[kCameras] = {new Feed(Camera::kBack), new Feed(Camera::kFront)};
    return *feeds[static_cast<uint32_t>(camera) % kCameras];
}

void Feed::Open() {
    bool first;
    {
        std::lock_guard<std::mutex> lock(mutex_);
        first = sessions_++ == 0;
        if (first) {
            fresh_ = hosted_ = false;  // a picture of the last time
        }
    }
    if (first) {
        Tell(Told::kOpened, camera_);
    }
}

void Feed::Close() {
    bool last;
    {
        std::lock_guard<std::mutex> lock(mutex_);
        last = sessions_ > 0 && --sessions_ == 0;
    }
    if (last) {
        Tell(Told::kClosed, camera_);
    }
}

bool Feed::IsOpen() {
    std::lock_guard<std::mutex> lock(mutex_);
    return sessions_ > 0;
}

bool Feed::Take(Picture* picture) {
    {
        std::lock_guard<std::mutex> lock(mutex_);
        if (!fresh_) {
            return false;
        }
        fresh_ = false;
        std::swap(*picture, arrived_);
    }
    Tell(Told::kNext, camera_);
    return true;
}

bool Feed::IsHosted() {
    std::lock_guard<std::mutex> lock(mutex_);
    return hosted_;
}

void Feed::Put(Picture* picture) {
    std::lock_guard<std::mutex> lock(mutex_);
    std::swap(*picture, arrived_);
    fresh_ = hosted_ = true;
}

void Feed::Clear() {
    std::lock_guard<std::mutex> lock(mutex_);
    fresh_ = hosted_ = false;
}

}  // namespace luzcam
