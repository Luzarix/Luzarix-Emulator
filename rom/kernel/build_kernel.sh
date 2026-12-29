#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Builds the Luzarix guest kernel and every module the image needs, in WSL `LuzarixBuild`, from the
# source archives `fetch_sources.py` downloaded (the revisions of the source image's kernel build, `sources.json`).
#
#   build_kernel.sh ARCHIVES SOURCE_KERNEL OUT [WORK]
#
# ARCHIVES: folder with the archives; SOURCE_KERNEL: the `kernel` file of the source image — its embedded
# configuration (IKCONFIG) is the base; OUT: bzImage, System.map, .config, release.txt and modules/lib/modules/
# <release>/ with every module (in-tree under kernel/, out-of-tree under extra/), stripped, signed with the build's
# own key, and one modules.dep for all of them.
# The configuration: IKCONFIG + common-modules/virtual-device fragments + luzarix.fragment (this folder); the source
# carries the changes of patches/.
set -euo pipefail

ARCHIVES=$(realpath "$1")
SOURCE_KERNEL=$(realpath "$2")
OUT=$(realpath -m "$3")
WORK=${4:-/work/kernel}
HERE=$(cd "$(dirname "$0")" && pwd)
JOBS=$(nproc)

log() { echo "[$(date +%H:%M:%S)] $*"; }

# The kernel's host tools (objtool, resolve_btfids, gendwarfksyms, sign-file) build against the distribution's
# libraries: libelf-dev libdw-dev zlib1g-dev libssl-dev libzstd-dev (offline: rom/pipeline/wsl/apt_offline.sh).
for header in libelf.h dwarf.h zlib.h zstd.h openssl/opensslv.h; do
    [ -e "/usr/include/$header" ] || { log "missing /usr/include/$header: install libelf-dev libdw-dev zlib1g-dev libssl-dev libzstd-dev"; exit 1; }
done

# Unpacks an archive into a folder once.
unpack() {
    local archive=$1 target=$2
    if [ ! -e "$target/.unpacked" ]; then
        log "unpacking $(basename "$archive")"
        rm -rf "$target" && mkdir -p "$target"
        tar -xzf "$archive" -C "$target"
        touch "$target/.unpacked"
    fi
}

mkdir -p "$WORK" "$OUT"
# The kernel's tools run `cd $(PWD)` unquoted: the build runs from a folder without spaces or parentheses.
cd "$WORK"
unpack "$ARCHIVES"/common-*.tgz "$WORK/src"
unpack "$ARCHIVES"/virtual-device-*.tgz "$WORK/virtual-device"
unpack "$ARCHIVES"/virtio-media-*.tgz "$WORK/virtio-media"
unpack "$ARCHIVES"/clang-r*.tgz "$WORK/tools/clang"
unpack "$ARCHIVES"/rust-*.tgz "$WORK/tools/rust"
unpack "$ARCHIVES"/clang-tools-bin.tgz "$WORK/tools/clang-tools"
unpack "$ARCHIVES"/build-tools-linux-x86.tgz "$WORK/tools/build-tools"

# Our changes to the kernel source (patches/), each applied once.
for change in "$HERE"/patches/*.patch; do
    [ -e "$change" ] || continue
    if ! patch -d "$WORK/src" -p1 -R --dry-run -s -f < "$change" > /dev/null 2>&1; then
        log "patch $(basename "$change")"
        patch -d "$WORK/src" -p1 -s -f < "$change"
    fi
done

# Only the pinned tools and the distribution's own folders: WSL appends Windows folders with spaces and parentheses.
export PATH="$WORK/tools/clang/bin:$WORK/tools/rust/bin:$WORK/tools/clang-tools/bin:$WORK/tools/build-tools/bin"
PATH="$PATH:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"
export LD_LIBRARY_PATH="$WORK/tools/build-tools/lib64:$WORK/tools/clang/lib:${LD_LIBRARY_PATH:-}"
if [ -d "$WORK/tools/rust/src/stdlibs/library" ]; then
    export RUST_LIB_SRC="$WORK/tools/rust/src/stdlibs/library"
elif [ -d "$WORK/tools/rust/lib/rustlib/src/rust/library" ]; then
    export RUST_LIB_SRC="$WORK/tools/rust/lib/rustlib/src/rust/library"
fi
# The version line of the kernel (/proc/version) names no user and no computer.
export KBUILD_BUILD_USER=luzarix KBUILD_BUILD_HOST=emulator
MAKE=(make -C "$WORK/src" ARCH=x86_64 LLVM=1 LLVM_IAS=1 KCFLAGS=-D__ANDROID_COMMON_KERNEL__ -j"$JOBS")

log "configuration: the source image's IKCONFIG + virtual device fragments + luzarix.fragment"
"$WORK/src/scripts/extract-ikconfig" "$SOURCE_KERNEL" > "$WORK/source.config"
cp "$WORK/source.config" "$WORK/src/.config"
# merge_config.sh splits on spaces: every fragment is read from a path without them.
cp "$HERE/luzarix.fragment" "$WORK/luzarix.fragment"
(cd "$WORK/src" && KCONFIG_CONFIG=.config scripts/kconfig/merge_config.sh -m .config \
    "$WORK/virtual-device/virtual_device_core.fragment" "$WORK/virtual-device/virtual_device.fragment" \
    "$WORK/luzarix.fragment" > "$WORK/merge.log")
"${MAKE[@]}" olddefconfig > "$WORK/olddefconfig.log"
for option in CONFIG_HYPERV=y CONFIG_HYPERV_TIMER=y CONFIG_RUST=y CONFIG_MODULE_SIG_ALL=y; do
    grep -qx "$option" "$WORK/src/.config" || { log "missing after olddefconfig: $option"; exit 1; }
done

log "building bzImage and modules ($JOBS jobs)"
"${MAKE[@]}" bzImage modules > "$WORK/build.log" 2>&1 || { tail -40 "$WORK/build.log"; exit 1; }
RELEASE=$("${MAKE[@]}" -s kernelrelease)
log "kernel $RELEASE"

log "external modules: goldfish, v4l2loopback, vkms, virtio-media"
EXT="$WORK/external"
rm -rf "$EXT" && mkdir -p "$EXT"
cp -r "$WORK/virtual-device/goldfish_drivers" "$EXT/goldfish"
cp -r "$WORK/virtual-device/uapi" "$EXT/uapi"
printf 'ccflags-y += -I$(src)/../uapi\nobj-m += goldfish_address_space.o goldfish_pipe.o goldfish_sync.o\n' > "$EXT/goldfish/Kbuild"
mkdir -p "$EXT/v4l2loopback" && cp "$WORK/virtual-device/v4l2loopback/"*.[ch] "$EXT/v4l2loopback/"
printf 'obj-m += v4l2loopback.o\n' > "$EXT/v4l2loopback/Kbuild"
cp -r "$WORK/virtual-device/vkms" "$EXT/vkms"
cp -r "$WORK/virtio-media/driver" "$EXT/virtio-media"
for module in goldfish v4l2loopback vkms virtio-media; do
    extra=()
    [ "$module" = vkms ] && extra=(CONFIG_DRM_VKMS=m)
    "${MAKE[@]}" M="$EXT/$module" "${extra[@]}" modules >> "$WORK/external.log" 2>&1 \
        || { tail -30 "$WORK/external.log"; exit 1; }
done

log "installing into $OUT"
rm -rf "$OUT/modules"
"${MAKE[@]}" INSTALL_MOD_PATH="$OUT/modules" INSTALL_MOD_STRIP=1 modules_install > "$WORK/install.log"
# Into the same tree: each install runs depmod over all of it, so the last modules.dep covers every module.
for module in goldfish v4l2loopback vkms virtio-media; do
    "${MAKE[@]}" M="$EXT/$module" INSTALL_MOD_PATH="$OUT/modules" INSTALL_MOD_STRIP=1 INSTALL_MOD_DIR=extra \
        modules_install >> "$WORK/install.log"
done
rm -f "$OUT/modules/lib/modules/$RELEASE/build" "$OUT/modules/lib/modules/$RELEASE/source"   # links into WORK
cp "$WORK/src/arch/x86/boot/bzImage" "$OUT/bzImage"
cp "$WORK/src/System.map" "$WORK/src/.config" "$OUT/"
echo "$RELEASE" > "$OUT/release.txt"
log "done: $OUT ($(find "$OUT" -name '*.ko' | wc -l) modules)"
