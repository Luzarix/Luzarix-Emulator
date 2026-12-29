// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// The board's codec service: Android's videos decoded by the computer the device runs on (ADR 0041).
//
//     android.hardware.media.c2-default-service on|off
//
// `off`: the device decodes by itself. The service runs all the same and offers nothing, because Android waits for every
// codec service that the image declares.

#include <android/binder_manager.h>
#include <android/binder_process.h>
#include <codec2/aidl/ComponentStore.h>
#include <signal.h>

#include <cstring>
#include <string>

#include "link.h"
#include "log.h"
#include "store.h"

namespace {

using aidl::android::hardware::media::c2::IComponentStore;
using aidl::android::hardware::media::c2::utils::ComponentStore;

constexpr int kThreads = 8;             // an app that waits in a call does not hold up the others
constexpr int kStartPatienceMs = 5000;  // the host asks its graphics card while Android starts

}  // namespace

int main(int count, char** arguments) {
    signal(SIGPIPE, SIG_IGN);
    const bool on = count > 1 && strcmp(arguments[1], "on") == 0;
    const std::string formats = on ? luzarix::video::Link::formats(kStartPatienceMs) : "";
    LOGI("%s", on ? ("the host decodes: " + (formats.empty() ? "nothing" : formats)).c_str() : "off");

    ABinderProcess_setThreadPoolMaxThreadCount(kThreads);
    ABinderProcess_startThreadPool();
    const auto store = ndk::SharedRefBase::make<ComponentStore>(
            std::make_shared<luzarix::video::Store>(luzarix::video::offered(formats)));
    const std::string name = std::string(IComponentStore::descriptor) + "/default";
    const binder_exception_t added = AServiceManager_addService(store->asBinder().get(), name.c_str());
    if (added != EX_NONE) {
        LOGE("%s cannot be registered: %d", name.c_str(), added);
        return 1;
    }
    ABinderProcess_joinThreadPool();
    return 1;
}
