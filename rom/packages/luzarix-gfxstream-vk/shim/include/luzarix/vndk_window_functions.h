// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//
// The LLNDK functions of libnativewindow that Mesa's gfxstream guest calls (AOSP declares them in
// <vndk/window.h>, which an NDK build cannot include next to <system/window.h> without redefining
// its types). Force-included into the Android part of the driver by the pkg-config shim.

#pragma once

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

struct ANativeWindow;
struct ANativeWindowBuffer;

int ANativeWindow_setUsage(struct ANativeWindow* window, uint64_t usage);
int ANativeWindow_dequeueBuffer(struct ANativeWindow* window, struct ANativeWindowBuffer** buffer,
                                int* fenceFd);
int ANativeWindow_queueBuffer(struct ANativeWindow* window, struct ANativeWindowBuffer* buffer,
                              int fenceFd);
int ANativeWindow_cancelBuffer(struct ANativeWindow* window, struct ANativeWindowBuffer* buffer,
                               int fenceFd);

#ifdef __cplusplus
}
#endif
