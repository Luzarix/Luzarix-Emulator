// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Lines of the device's log.
#pragma once

#define LOG_TAG "luzarix-video"
#ifdef LUZVIDEO_TEST
#include <cstdio>
#define LOGLINE(level, format, ...) fprintf(stderr, level " " format "\n", ##__VA_ARGS__)
#define LOGI(...) LOGLINE("I", __VA_ARGS__)
#define LOGW(...) LOGLINE("W", __VA_ARGS__)
#define LOGE(...) LOGLINE("E", __VA_ARGS__)
#else
#include <android/log.h>
#define LOGI(...) __android_log_print(ANDROID_LOG_INFO, LOG_TAG, __VA_ARGS__)
#define LOGW(...) __android_log_print(ANDROID_LOG_WARN, LOG_TAG, __VA_ARGS__)
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, LOG_TAG, __VA_ARGS__)
#endif
