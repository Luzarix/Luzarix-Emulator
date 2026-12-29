// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
package android.hardware;

// Android's own file lies in its framework, which the build does not fetch: only the name of the class matters.
@NdkOnlyStableParcelable parcelable HardwareBuffer ndk_header "android/hardware_buffer_aidl.h";
