#!/system/bin/sh
# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
# In the device: adb shell hello
echo "$(getprop debug.my_image.greeting) from my image"
cat /product/etc/my-image/welcome.txt
