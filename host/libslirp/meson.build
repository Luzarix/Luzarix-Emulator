# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
# libslirp for crosvm on Windows (ADR 0019): libslirp and GLib at pinned versions, every library a separate DLL so
# the LGPL parts (GLib, proxy-libintl) are files a user can replace. Built by build.ps1 in a copy of this folder.
project('luzarix-libslirp', 'c', meson_version : '>= 1.12')

# On Windows libslirp asks for an `iconv` dependency, which only a static GLib needs (its pkg-config file does not
# name iconv). The shared GLib built here carries its own (win_iconv in gconvert.c), so the dependency is empty.
meson.override_dependency('iconv', declare_dependency())

# GLib first: it provides the `glib-2.0` dependency that libslirp asks for.
subproject('glib')
subproject('libslirp')
