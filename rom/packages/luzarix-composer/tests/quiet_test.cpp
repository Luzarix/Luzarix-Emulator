// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

#include "../src/quiet.h"

using luzarix::now;
using luzarix::Quiet;

namespace {

constexpr int64_t kMs = 1'000'000;

#define CHECK(what) \
    if (!(what)) fprintf(stderr, "line %d: %s\n", __LINE__, #what), exit(1)

struct Rest {
    Quiet* quiet;
    int64_t ended = 0;
    bool waited = false;
};

void* rest(void* arg) {
    auto* one = static_cast<Rest*>(arg);
    one->waited = one->quiet->rest();
    one->ended = now();
    return nullptr;
}

void calls_keep_the_signal_going() {
    Quiet quiet{200 * kMs};
    quiet.called();
    const int64_t began = now();
    CHECK(!quiet.rest());
    CHECK(now() - began < 100 * kMs);
}

void a_quiet_signal_goes_on_with_the_next_call() {
    Quiet quiet{20 * kMs};
    quiet.called();
    usleep(40'000);
    Rest one{&quiet};
    pthread_t thread;
    pthread_create(&thread, nullptr, rest, &one);
    while (!quiet.resting()) usleep(1'000);
    usleep(60'000);
    CHECK(one.ended == 0);
    const int64_t called = now();
    quiet.called();
    pthread_join(thread, nullptr);
    CHECK(one.waited && one.ended >= called && one.ended - called < 1'000 * kMs);
    CHECK(!quiet.resting());
}

void one_call_is_enough_every_time() {
    for (int round = 0; round < 500; ++round) {
        Quiet quiet{500 * kMs};     // never called yet: it rests at once
        Rest one{&quiet};
        pthread_t thread;
        pthread_create(&thread, nullptr, rest, &one);
        while (!quiet.resting()) sched_yield();
        quiet.called();
        pthread_join(thread, nullptr);
        CHECK(one.waited && !quiet.resting());
    }
}

}  // namespace

int main() {
    calls_keep_the_signal_going();
    a_quiet_signal_goes_on_with_the_next_call();
    one_call_is_enough_every_time();
    puts("composer: 3 tests passed");
    return 0;
}
