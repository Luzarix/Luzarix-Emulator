#!/usr/bin/env bash
# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
# Offline apt for the LuzarixBuild WSL distribution (stage A3).
#
# For a PC whose VPN drops the NAT traffic of WSL: Windows downloads, and the distribution installs from a local
# mirror (<dev root>/downloads/apt-mirror/ubuntu; LUZARIX_DEV_ROOT is the dev root as a WSL path, ADR 0025). apt still checks everything:
# the InRelease files are verified against the Ubuntu archive keyring, packages against their hashes.
#
#   apt_offline.sh sources          point apt at the mirror (once)
#   apt_offline.sh uris PKG...      print "URL pool-path size" lines for missing packages
#   apt_offline.sh install PKG...   install from the mirror
set -euo pipefail

MIRROR=${LUZARIX_DEV_ROOT:?set LUZARIX_DEV_ROOT (a WSL path)}/downloads/apt-mirror/ubuntu
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

case "${1:-}" in
  sources)
    sed 's/\r$//' "$HERE/99luzarix-offline.conf" > /etc/apt/apt.conf.d/99luzarix-offline
    rm -f /etc/apt/sources.list.d/ubuntu.sources
    cat > /etc/apt/sources.list.d/luzarix-mirror.list <<EOF
deb [signed-by=/usr/share/keyrings/ubuntu-archive-keyring.gpg] file:$MIRROR noble main universe
deb [signed-by=/usr/share/keyrings/ubuntu-archive-keyring.gpg] file:$MIRROR noble-updates main universe
EOF
    apt-get update -qq
    ;;
  uris)
    shift
    # apt verifies the SHA-256 of the Packages index when it installs; the size is informative.
    apt-get install -y -qq --print-uris "$@" | sed -n "s|^'file:$MIRROR/\([^']*\)' \S* \([0-9]*\) .*|http://archive.ubuntu.com/ubuntu/\1 \1 \2|p"
    ;;
  install)
    shift
    DEBIAN_FRONTEND=noninteractive apt-get install -y -qq "$@"
    ;;
  *)
    echo "usage: $0 sources | uris PKG... | install PKG..." >&2
    exit 2
    ;;
esac
