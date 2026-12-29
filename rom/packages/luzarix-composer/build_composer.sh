#!/usr/bin/env bash
# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
# Builds `libluzh.so` for Android x86_64 with the NDK alone and runs its tests on this computer (Linux, static).
#
#   build_composer.sh --ndk <android-ndk-r30> --out <folder>
#
# Output: libluzh.so and composer.json (its SHA-256 and size), the input of `build_image.py --composer`.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
API=35
NAME=libluzh.so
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
FLAGS=(--target="x86_64-linux-android$API" -std=c++20 -O2 -Wall -Wextra -Werror -fno-exceptions -fno-rtti -fvisibility=hidden
    -ffile-prefix-map="$HERE"=luzarix-composer)

"$BIN/clang++" "${FLAGS[@]}" -static -static-libstdc++ "$HERE/src/quiet.cpp" "$HERE/tests/quiet_test.cpp" -o "$WORK/quiet_test"
timeout 60 "$WORK/quiet_test"

# It stands in for libbase.so in the composer's list of libraries, so it brings that one along.
"$BIN/clang++" "${FLAGS[@]}" -shared -nostdlib++ -Wl,-soname,libbase.so -o "$WORK/libbase.so" -x c++ /dev/null
"$BIN/clang++" "${FLAGS[@]}" -fPIC -shared -nostdlib++ -Wl,-soname,$NAME -Wl,-z,defs -Wl,--gc-sections \
    -Wl,-z,max-page-size=16384 "$HERE/src/quiet.cpp" "$HERE/src/composer.cpp" \
    -Wl,--no-as-needed "$WORK/libbase.so" -Wl,--as-needed -ldl -o "$OUT/$NAME"
"$BIN/llvm-strip" --strip-unneeded "$OUT/$NAME"
printf '{"file": "%s", "sha256": "%s", "size_bytes": %s, "android_api": %s}\n' "$NAME" \
    "$(sha256sum "$OUT/$NAME" | cut -d' ' -f1)" "$(stat -c %s "$OUT/$NAME")" "$API" > "$OUT/composer.json"
cat "$OUT/composer.json"
"$BIN/llvm-readelf" -d --dyn-syms "$OUT/$NAME" | grep -E 'NEEDED|SONAME|GLOBAL|WEAK'
