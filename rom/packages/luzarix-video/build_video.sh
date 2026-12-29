#!/usr/bin/env bash
# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
# Builds the board's codec service for Android x86_64 with the NDK, against the libraries of the image it is for, and runs
# the tests of its part without Codec2 on this computer (Linux, static).
#
#   build_video.sh --ndk <android-ndk-r30> --sources <downloads> --libraries <folder> --out <folder>
#
# --sources: the archives of `sources.json` (`python3 sources.py fetch <downloads>` gets them).
# --libraries: the libraries of the image (`python3 rom/pipeline/video_libraries.py <super.img> <folder>`).
# Output: the service and video.json (its SHA-256 and those of the libraries), the input of `build_image.py --video`.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
API=35
NAME=android.hardware.media.c2-default-service
FOLDER=/vendor/lib64/luzarix-video
NDK="" SOURCES="" LIBRARIES="" OUT=""
while [ $# -gt 0 ]; do
    case "$1" in
        --ndk) NDK="$2" ;; --sources) SOURCES="$2" ;; --libraries) LIBRARIES="$2" ;; --out) OUT="$2" ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
    shift 2
done
[ -n "$NDK" ] && [ -n "$SOURCES" ] && [ -n "$LIBRARIES" ] && [ -n "$OUT" ] ||
    { echo "--ndk, --sources, --libraries and --out are needed" >&2; exit 2; }

TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64"
BIN="$TOOLCHAIN/bin"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT"
python3 "$HERE/sources.py" unpack "$SOURCES" "$WORK/aosp"
AOSP="$WORK/aosp"

# The C++ side of the interfaces, as the image's libraries have it.
interfaces() {   # folder, version
    local include=()
    for folder in media/c2/aidl media/bufferpool/aidl common/aidl common/fmq/aidl graphics/common/aidl; do
        include+=("-I$AOSP/interfaces/$folder")
    done
    find "$AOSP/interfaces/$1/android" -name '*.aidl' -print0 | xargs -0 "$AOSP/tools/aidl" --lang=ndk --structured \
        --stability=vintf --min_sdk_version=29 --version "$2" --hash none "${include[@]}" "-I$HERE/shim/aidl" \
        -h "$WORK/aidl" -o "$WORK/aidl-sources"
}
mkdir -p "$WORK/aidl" "$WORK/aidl-sources"
interfaces media/c2/aidl 2
interfaces media/bufferpool/aidl 2
interfaces common/aidl 2
interfaces common/fmq/aidl 1

# The image's libraries use Android's own libc++, whose names differ from those of the NDK's.
mkdir -p "$WORK/libcxx"
sed 's/__ndk1/__1/' "$TOOLCHAIN/sysroot/usr/include/c++/v1/__config_site" > "$WORK/libcxx/__config_site"

INCLUDE=("-I$HERE/shim/include")
CODEC2=("av/media/codec2/core/include" "av/media/codec2/vndk/include")
for folder in "${CODEC2[@]}" av/media/codec2/components/base/include av/media/codec2/hal/aidl/include \
    av/media/codec2/hal/common/include av/media/codec2/sfplugin/utils av/media/module/bufferpool/2.0/include \
    av/media/module/foundation/include core/libutils/include core/libutils/binder/include core/libcutils/include \
    core/libsystem/include libbase/include libfmq/include logging/liblog/include libhardware \
    native/libs/binder/ndk/include_cpp native/libs/binder/ndk/include_ndk native/libs/binder/ndk/include_platform \
    native/libs/nativewindow/include native/libs/nativebase/include native/libs/ui/include native/libs/arect/include; do
    [ -d "$AOSP/$folder" ] || { echo "$folder is missing in the sources" >&2; exit 1; }
    INCLUDE+=(-isystem "$AOSP/$folder")
done
FLAGS=(--target="x86_64-linux-android$API" -std=c++20 -O2 -Wall -Wextra -Werror -Wno-invalid-specialization
    -fno-exceptions -fno-rtti -ffile-prefix-map="$HERE"=luzarix-video)

PARTS=(component formats link main parameters picture session store)
for name in "${PARTS[@]}"; do
    "$BIN/clang++" "${FLAGS[@]}" -fPIC -D__ANDROID_VENDOR__ -D__ANDROID_VNDK__ -isystem "$WORK/libcxx" \
        "${INCLUDE[@]}" -isystem "$WORK/aidl" -c "$HERE/src/$name.cpp" -o "$WORK/$name.o" &
done
for name in formats link picture session; do
    "$BIN/clang++" "${FLAGS[@]}" -DLUZVIDEO_TEST "${INCLUDE[@]}" -c "$HERE/src/$name.cpp" -o "$WORK/$name.test.o" &
done
"$BIN/clang++" "${FLAGS[@]}" -DLUZVIDEO_TEST "${INCLUDE[@]}" -c "$HERE/tests/session_test.cpp" -o "$WORK/session_test.o" &
for job in $(jobs -p); do wait "$job"; done

"$BIN/clang++" "${FLAGS[@]}" -static -static-libstdc++ "$WORK"/*.test.o "$WORK/session_test.o" -o "$WORK/session_test"
timeout 60 "$WORK/session_test" || { echo "the session test failed or stood still (status $?)" >&2; exit 1; }

# The service names every library of the folder itself: a search path of a program does not count for its libraries.
OBJECTS=("${PARTS[@]/#/$WORK/}")
"$BIN/clang++" --target="x86_64-linux-android$API" -pie -nostdlib++ "${OBJECTS[@]/%/.o}" \
    -Wl,--no-as-needed "$LIBRARIES"/inside/*.so "$LIBRARIES"/outside/*.so -llog -Wl,-z,defs -Wl,--allow-shlib-undefined \
    -Wl,--enable-new-dtags -Wl,-rpath,"$FOLDER" -Wl,-z,max-page-size=16384 -Wl,--gc-sections -o "$OUT/$NAME"
"$BIN/llvm-strip" --strip-unneeded "$OUT/$NAME"
python3 - "$OUT" "$NAME" "$API" "$LIBRARIES/inside" <<'PYTHON'
import hashlib, json, pathlib, sys

out, name, api, inside = pathlib.Path(sys.argv[1]), sys.argv[2], int(sys.argv[3]), pathlib.Path(sys.argv[4])
digest = lambda path: hashlib.sha256(path.read_bytes()).hexdigest()
stamp = {"file": name, "sha256": digest(out / name), "size_bytes": (out / name).stat().st_size, "android_api": api,
         "libraries": {path.name: digest(path) for path in sorted(inside.glob("*.so"))}}
(out / "video.json").write_text(json.dumps(stamp, indent=1) + "\n", encoding="utf-8")
PYTHON
cat "$OUT/video.json"
