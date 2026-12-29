// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The frame signal of the image's composer rests while nothing is drawn (ADR 0054).
//
// The composer calls its present fences unreliable, and SurfaceFlinger never switches the signal of such a composer off:
// 60 times a second two processes wake up for a picture that stands still. The signal's thread sleeps with
// `std::this_thread::sleep_for` until the next whole multiple of the period, then calls SurfaceFlinger. This library stands
// before libc++ and libbinder_ndk in the composer's list of libraries. Its `sleep_for` lasts until SurfaceFlinger calls the
// composer again, once it has not called for a second. The times stay multiples of the period over any pause, so what
// SurfaceFlinger has calculated of the frames to come stays right.
#include <android/binder_ibinder.h>
#include <dlfcn.h>
#include <errno.h>
#include <string.h>
#include <sys/prctl.h>
#include <time.h>

#include "quiet.h"

namespace {

constexpr char kClient[] = "android.hardware.graphics.composer3.IComposerClient";
constexpr char kThread[] = "_thread";       // the end of the name of the signal's thread
constexpr int64_t kSecond = 1'000'000'000;

constinit luzarix::Quiet gQuiet{kSecond};
constinit AIBinder_Class_onTransact gTransact = nullptr;

/// Every call of SurfaceFlinger comes here before the composer sees it.
binder_status_t transact(AIBinder* binder, transaction_code_t code, const AParcel* in, AParcel* out) {
    gQuiet.called();
    return gTransact(binder, code, in, out);
}

bool isSignalThread() {
    char name[17] = {};
    prctl(PR_GET_NAME, name);
    const size_t length = strlen(name), wanted = sizeof(kThread) - 1;
    return length >= wanted && strcmp(name + length - wanted, kThread) == 0;
}

}  // namespace

extern "C" __attribute__((visibility("default"))) AIBinder_Class* AIBinder_Class_define(
        const char* descriptor, AIBinder_Class_onCreate onCreate, AIBinder_Class_onDestroy onDestroy,
        AIBinder_Class_onTransact onTransact) {
    using Define = decltype(&AIBinder_Class_define);
    void* binder = dlopen("libbinder_ndk.so", RTLD_NOW);
    const auto define = reinterpret_cast<Define>(dlsym(binder, "AIBinder_Class_define"));
    if (strcmp(descriptor, kClient) == 0) {
        gTransact = onTransact;
        onTransact = transact;
    }
    return define(descriptor, onCreate, onDestroy, onTransact);
}

/// `std::this_thread::sleep_for(const std::chrono::nanoseconds&)` of the platform's libc++.
extern "C" __attribute__((visibility("default"))) void luzarix_sleep_for(const int64_t* nanoseconds) __asm__(
        "_ZNSt3__111this_thread9sleep_forERKNS_6chrono8durationIxNS_5ratioILl1ELl1000000000EEEEE");

void luzarix_sleep_for(const int64_t* nanoseconds) {
    // Without a client whose calls are seen nothing would end the rest.
    if (gTransact != nullptr && isSignalThread() && gQuiet.rest()) return;
    if (*nanoseconds <= 0) return;
    timespec left{.tv_sec = *nanoseconds / kSecond, .tv_nsec = static_cast<long>(*nanoseconds % kSecond)};
    while (nanosleep(&left, &left) != 0 && errno == EINTR) {
    }
}
