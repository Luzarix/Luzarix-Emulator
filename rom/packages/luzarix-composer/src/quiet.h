// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
#pragma once

#include <pthread.h>

#include <atomic>
#include <cstdint>

namespace luzarix {

/// Nanoseconds of the clock the frame signal is counted in (CLOCK_MONOTONIC).
int64_t now();

/// Whether the frame signal may rest: SurfaceFlinger has not called the composer for a while.
class Quiet {
  public:
    explicit constexpr Quiet(int64_t after) : after_(after) {}

    /// SurfaceFlinger calls the composer.
    void called();

    /// Returns at once while calls come, else with the next call. True when it waited.
    bool rest();

    bool resting() const { return resting_.load(); }

  private:
    bool quiet() const { return now() - last_.load() >= after_; }

    const int64_t after_;
    std::atomic<int64_t> last_{0};
    std::atomic<bool> resting_{false};
    pthread_mutex_t lock_ = PTHREAD_MUTEX_INITIALIZER;
    pthread_cond_t call_ = PTHREAD_COND_INITIALIZER;
};

}  // namespace luzarix
