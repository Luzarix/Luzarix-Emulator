#!/usr/bin/env bash
# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
# Builds `libluzcamio.so` for Android x86_64 with the NDK alone and runs its tests on this computer (Linux, static).
#
#   build_camera.sh --ndk <android-ndk-r30> --out <folder>
#
# Output: libluzcamio.so and camera.json (its SHA-256 and size), the input of `build_image.py --camera`.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
API=35
NDK="" OUT=""
while [ $# -gt 0 ]; do
    case "$1" in
        --ndk) NDK="$2" ;;
        --out) OUT="$2" ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
    shift 2
done
[ -n "$NDK" ] && [ -n "$OUT" ] || { echo "--ndk and --out are needed" >&2; exit 2; }

BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT"
SOURCES=(feed link media test_picture)
FLAGS=(--target="x86_64-linux-android$API" -std=c++20 -O2 -Wall -Wextra -Werror -fno-exceptions -fno-rtti
    -ffile-prefix-map="$HERE"=luzarix-camera)

for name in "${SOURCES[@]}"; do
    "$BIN/clang++" "${FLAGS[@]}" -fPIC -c "$HERE/src/$name.cpp" -o "$WORK/$name.o" &
    "$BIN/clang++" "${FLAGS[@]}" -DLUZCAM_TEST -c "$HERE/src/$name.cpp" -o "$WORK/$name.test.o" &
done
"$BIN/clang++" "${FLAGS[@]}" -c "$HERE/tests/camera_test.cpp" -o "$WORK/camera_test.o" &
for job in $(jobs -p); do wait "$job"; done

"$BIN/clang++" "${FLAGS[@]}" -static -static-libstdc++ "$WORK"/*.test.o "$WORK/camera_test.o" -o "$WORK/camera_test"
timeout 60 "$WORK/camera_test"

"$BIN/clang++" "${FLAGS[@]}" -shared -static-libstdc++ -Wl,-soname,libluzcamio.so -Wl,-z,defs -Wl,--gc-sections \
    -Wl,-z,max-page-size=16384 -Wl,--version-script="$HERE/src/exports.map" \
    "$WORK/feed.o" "$WORK/link.o" "$WORK/media.o" "$WORK/test_picture.o" -llog -o "$OUT/libluzcamio.so"
"$BIN/llvm-strip" --strip-unneeded "$OUT/libluzcamio.so"
printf '{"file": "libluzcamio.so", "sha256": "%s", "size_bytes": %s, "android_api": %s}\n' \
    "$(sha256sum "$OUT/libluzcamio.so" | cut -d' ' -f1)" "$(stat -c %s "$OUT/libluzcamio.so")" "$API" > "$OUT/camera.json"
cat "$OUT/camera.json"
