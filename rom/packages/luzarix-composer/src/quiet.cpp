// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
#include "quiet.h"

#include <time.h>

namespace luzarix {

int64_t now() {
    timespec at{};
    clock_gettime(CLOCK_MONOTONIC, &at);
    return at.tv_sec * INT64_C(1'000'000'000) + at.tv_nsec;
}

void Quiet::called() {
    last_.store(now());
    // The thread that rests says so before it looks at the last call: one of the two sees the other.
    if (!resting_.load()) return;
    pthread_mutex_lock(&lock_);
    pthread_cond_broadcast(&call_);
    pthread_mutex_unlock(&lock_);
}

bool Quiet::rest() {
    if (!quiet()) return false;
    pthread_mutex_lock(&lock_);
    resting_.store(true);
    while (quiet()) pthread_cond_wait(&call_, &lock_);
    resting_.store(false);
    pthread_mutex_unlock(&lock_);
    return true;
}

}  // namespace luzarix
