// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//
// The part of AOSP's libbase (`android-base/properties.h`) that Mesa's gfxstream guest uses, over
// the NDK's system property API, so the driver builds with the NDK alone and needs no libbase.so.

#pragma once

#include <sys/system_properties.h>

#include <string>

namespace android {
namespace base {

inline std::string GetProperty(const std::string& key, const std::string& default_value) {
    char value[PROP_VALUE_MAX] = {};
    const int length = __system_property_get(key.c_str(), value);
    return length > 0 ? std::string(value, static_cast<size_t>(length)) : default_value;
}

}  // namespace base
}  // namespace android
