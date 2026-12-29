#!/system/bin/sh
# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
# Runs once, as root, after the device's first start with the layer. What it prints goes to the device's kernel log.
mkdir -p /sdcard/Documents
cp /product/etc/my-image/welcome.txt /sdcard/Documents/
echo "the first start is done"
