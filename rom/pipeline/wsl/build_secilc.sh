#!/usr/bin/env bash
# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
# Builds secilc 3.11 (libsepol 3.11, static) into /opt/selinux-3.11 in the LuzarixBuild distribution.
# Ubuntu 24.04 ships 3.5, which cannot read the policy of current Android (allowx nlmsg, libsepol >= 3.8).
# Sources: <dev root>/downloads/selinux-3.11 (SHA-256 from the SELinuxProject release page; ADR 0025), or the folder
# given as the first argument. LUZARIX_DEV_ROOT is the dev root as a WSL path.
set -euo pipefail

SRC=${1:-${LUZARIX_DEV_ROOT:?set LUZARIX_DEV_ROOT (a WSL path) or pass the source folder}/downloads/selinux-3.11}
PREFIX=/opt/selinux-3.11
WORK=/work/selinux-build

echo "79f3d2c88f44b7eb5cf54d9792e03232297e17f97a179163f2750099a00f164d  $SRC/libsepol-3.11.tar.gz" | sha256sum -c -
echo "1fb7de005d35ae0ac6ff8f8fc955d08a15b5c1a67e961b97ef987576af0db11a  $SRC/secilc-3.11.tar.gz" | sha256sum -c -
rm -rf "$WORK" && mkdir -p "$WORK" && cd "$WORK"
tar -xzf "$SRC/libsepol-3.11.tar.gz"
tar -xzf "$SRC/secilc-3.11.tar.gz"
make -C libsepol-3.11 -j"$(nproc)" PREFIX="$PREFIX" DESTDIR=/ install >/dev/null
make -C secilc-3.11 -j"$(nproc)" PREFIX="$PREFIX" DESTDIR=/ \
     CFLAGS="-O2 -I$PREFIX/include" LDFLAGS="-L$PREFIX/lib -static" secilc >/dev/null
install -m 0755 secilc-3.11/secilc "$PREFIX/bin/secilc"
"$PREFIX/bin/secilc" --help | head -1
rm -rf "$WORK"
