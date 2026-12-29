#!/usr/bin/env bash
# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
# Builds the guest gfxstream Vulkan driver (Mesa gfxstream_vk) for Android x86_64 with the NDK alone: the virtio-gpu
# transport only (no goldfish), libc++ and libdrm linked in, so the driver needs nothing but LLNDK libraries.
# Inputs are pinned in driver.json and checked by SHA-256; Linux (WSL) with python3, pkg-config, bison, flex.
#
#   build_driver.sh --mesa <mesa-<commit>.tar.gz> --libdrm <libdrm-<v>.tar.xz> --ndk <android-ndk-r30>
#       --minigbm <cros_gralloc_handle.h> --gralloc-cb <gralloc_cb_bp.h> --tools <venv with meson, ninja, mako>
#       --work <scratch folder> --out <folder>
#
# Output: <out>/vulkan.ranchu.so (the file name the image's Vulkan HAL loads), <out>/vulkan.ranchu.json and <out>/NOTICE.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
while [ $# -gt 0 ]; do
    case "$1" in
        --mesa) MESA="$2" ;; --libdrm) LIBDRM="$2" ;; --ndk) NDK="$2" ;; --minigbm) MINIGBM="$2" ;;
        --gralloc-cb) GRALLOC_CB="$2" ;; --tools) TOOLS="$2" ;; --work) WORK="$2" ;; --out) OUT="$2" ;;
        *) echo "unknown argument $1" >&2; exit 2 ;;
    esac
    shift 2
done
for name in MESA LIBDRM NDK MINIGBM GRALLOC_CB TOOLS WORK OUT; do
    [ -n "${!name:-}" ] || { echo "missing --${name,,}" >&2; exit 2; }
done

pin() { python3 -c "import json,sys; d=json.load(open('$HERE/driver.json')); print(d['$1']['$2'])"; }
check() {
    local actual
    actual="$(sha256sum "$1" | cut -d' ' -f1)"
    [ "$actual" = "$2" ] || { echo "$1: sha256 $actual, expected $2" >&2; exit 1; }
}
check "$MESA" "$(pin mesa sha256)"
check "$LIBDRM" "$(pin libdrm sha256)"
check "$MINIGBM" "$(pin minigbm_handle sha256)"
check "$GRALLOC_CB" "$(pin gralloc_cb sha256)"
COMMIT="$(pin mesa commit)"
API="$(pin ndk api_level)"
export PATH="$TOOLS/bin:$PATH"

# Sources: the pinned tarball, our patches, libdrm for meson's fallback (no download).
rm -rf "$WORK/src" "$WORK/build" "$WORK/deps"
mkdir -p "$WORK" "$OUT"
tar -xzf "$MESA" -C "$WORK"
mv "$WORK/mesa-$COMMIT" "$WORK/src"
for patch in "$HERE"/patches/*.patch; do
    patch -d "$WORK/src" -p1 --forward --quiet < "$patch"
done
mkdir -p "$WORK/src/subprojects/packagecache"
cp "$LIBDRM" "$WORK/src/subprojects/packagecache/"

# What an AOSP build would provide: header-only pkg-config entries and our shims (shim/include).
DEPS="$WORK/deps"
mkdir -p "$DEPS/pkgconfig" "$DEPS/minigbm/cros_gralloc" "$DEPS/gralloc_cb"
cp -r "$HERE/shim/include" "$DEPS/shim"
cp "$MINIGBM" "$DEPS/minigbm/cros_gralloc/"
cp "$GRALLOC_CB" "$DEPS/gralloc_cb/"
pc() { printf 'Name: %s\nDescription: Luzarix NDK build\nVersion: 1.0\nCflags: %s\nLibs:\n' "$1" "$2" > "$DEPS/pkgconfig/$1.pc"; }
pc android-base "-I$DEPS/shim"
pc android-utils "-I$DEPS/shim"
pc android-arect ""
pc android-nativebase-headers "-I$DEPS/shim -include luzarix/vndk_window_functions.h"
pc android-minigbm-headers "-I$DEPS/minigbm"
pc android-aemu-gralloc-headers "-I$DEPS/gralloc_cb"

BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
cat > "$WORK/android-x86_64" <<EOF
[binaries]
ar = '$BIN/llvm-ar'
c = ['$BIN/x86_64-linux-android$API-clang']
cpp = ['$BIN/x86_64-linux-android$API-clang++', '-fno-exceptions', '-fno-unwind-tables', '-fno-asynchronous-unwind-tables', '--start-no-unused-arguments', '-static-libstdc++', '--end-no-unused-arguments']
c_ld = 'lld'
cpp_ld = 'lld'
pkg-config = '$(command -v pkg-config)'
strip = '$BIN/llvm-strip'

[host_machine]
system = 'android'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'

[properties]
pkg_config_libdir = ['$DEPS/pkgconfig']

[built-in options]
c_args = ['-DANDROID']
cpp_args = ['-DANDROID']
EOF

OPTIONS=(
    -Dbuildtype=release -Db_ndebug=true -Dplatforms=android "-Dplatform-sdk-version=$API" -Dandroid-stub=true
    -Dandroid-libbacktrace=disabled -Dvulkan-drivers=gfxstream -Dgallium-drivers= -Dopengl=false -Degl=disabled
    -Dgles1=disabled -Dgles2=disabled -Dglx=disabled -Dgbm=disabled -Dllvm=disabled -Dallow-fallback-for=libdrm
    -Dlibdrm:default_library=static -Dzstd=disabled -Dzlib=disabled -Dshader-cache=disabled -Dvalgrind=disabled
    -Dlibunwind=disabled -Dperfetto=false -Dexpat=disabled
)
(cd "$WORK/src" && meson setup "$WORK/build" --cross-file "$WORK/android-x86_64" --wrap-mode=nodownload "${OPTIONS[@]}")
ninja -C "$WORK/build" src/gfxstream/guest/vulkan/libvulkan_gfxstream.so

"$BIN/llvm-strip" --strip-unneeded -o "$OUT/vulkan.ranchu.so" "$WORK/build/src/gfxstream/guest/vulkan/libvulkan_gfxstream.so"
python3 - "$OUT" "$COMMIT" "$API" "${OPTIONS[*]}" "$HERE/patches" <<'EOF'
import hashlib, json, sys
from pathlib import Path
out, commit, api, options = Path(sys.argv[1]), sys.argv[2], int(sys.argv[3]), sys.argv[4].split()
driver = out / "vulkan.ranchu.so"
patches = [{"file": p.name, "sha256": hashlib.sha256(p.read_bytes()).hexdigest()}
           for p in sorted(Path(sys.argv[5]).glob("*.patch"))]
stamp = {"file": driver.name, "sha256": hashlib.sha256(driver.read_bytes()).hexdigest(), "size_bytes": driver.stat().st_size,
         "mesa_commit": commit, "patches": patches, "android_api": api, "meson_options": options,
         "transport": "virtio-gpu (no goldfish)"}
(out / "vulkan.ranchu.json").write_text(json.dumps(stamp, indent=2) + "\n", encoding="utf-8")
print(json.dumps(stamp))
EOF

# NOTICE: the licences of everything linked into the driver, taken from the inputs themselves.
python3 - "$OUT" "$WORK/src" "$(pin libdrm version)" "$MINIGBM" "$GRALLOC_CB" "$NDK" "$HERE" "$COMMIT" <<'EOF'
import re, sys
from pathlib import Path
out, mesa, libdrm, minigbm, gralloc_cb, ndk, here, commit = sys.argv[1:]
mesa = Path(mesa)

def head_comment(path):
    """The licence comment of a source file: its first comment block that mentions a copyright."""
    text = Path(path).read_text(encoding="utf-8")
    for block in re.findall(r"/\*.*?\*/", text, re.S):
        if "Copyright" in block:
            return "\n".join(line.strip().lstrip("/*").strip() for line in block.splitlines()).strip()
    raise SystemExit(f"no licence comment in {path}")

def libcxx(notice):
    """The libc++ part of the NDK toolchain notice (Apache-2.0 WITH LLVM-exception, legacy NCSA / MIT)."""
    text = Path(notice).read_text(encoding="utf-8")
    marker = "The LLVM Project is under the Apache License v2.0 with LLVM Exceptions:"
    at = text.index("The libc++ library is dual licensed")
    start = text.rfind("=" * 30, 0, text.rfind(marker, 0, at))
    end = text.rfind("=" * 30, at, text.find(marker, at))
    return text[start:end].strip()

def spdx(name):
    text = (mesa / "licenses" / name).read_text(encoding="utf-8")
    return text.split("License-Text:", 1)[1].strip() if "License-Text:" in text else text.strip()

parts = [
    "Luzarix guest Vulkan driver (vulkan.ranchu.so): Mesa gfxstream_vk built with the Android NDK alone.\n"
    f"Sources: https://gitlab.freedesktop.org/mesa/mesa/-/tree/{commit} with the patches and shims of\n"
    "rom/packages/luzarix-gfxstream-vk (Luzarix Emulator); libdrm " + libdrm + " (https://dri.freedesktop.org/libdrm/);\n"
    "the C++ runtime is the NDK's static libc++.",
    "== Mesa (MIT; parts of the gfxstream guest code Apache-2.0) ==\n\n" + spdx("MIT") + "\n\n" + spdx("Apache-2.0"),
    f"== libdrm {libdrm} (MIT) ==\n\n" + head_comment(mesa / "subprojects" / f"libdrm-{libdrm}" / "xf86drm.c"),
    "== minigbm: cros_gralloc_handle.h (BSD-3-Clause) ==\n\n" + head_comment(minigbm) + "\n\n"
    + (Path(here) / "notices" / "minigbm-LICENSE").read_text(encoding="utf-8").strip(),
    "== gfxstream: gralloc_cb_bp.h (Apache-2.0, text above) ==\n\n" + head_comment(gralloc_cb),
    "== libc++ of the Android NDK (Apache-2.0 WITH LLVM-exception) ==\n\n" + libcxx(Path(ndk) / "NOTICE.toolchain"),
]
(Path(out) / "NOTICE").write_text("\n\n\n".join(parts) + "\n", encoding="utf-8")
EOF
