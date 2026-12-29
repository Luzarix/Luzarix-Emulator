# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
<#
.SYNOPSIS
  Builds libslirp for crosvm on Windows from pinned sources, GLib and its LGPL parts as separate DLLs (ADR 0019).

.DESCRIPTION
  crosvm's network device (`net_util`, feature `slirp`) links libslirp through its import library `libslirp.lib`.
  The prebuilt that crosvm's build downloads links GLib, libintl and libiconv statically and was built from MSYS2
  packages of unknown revisions. This recipe builds, with MSVC and meson (both pinned):

  - libslirp at the tag of `subprojects/libslirp.wrap` (BSD-3-Clause),
  - GLib at the release of `subprojects/glib.wrap` (LGPL-2.1-or-later) with the subprojects its own wraps pin by
    SHA-256 (PCRE2: BSD-3-Clause; proxy-libintl: LGPL-2.0-or-later; libffi and zlib are built for GLib's other
    libraries but libslirp does not load them),

  every library a DLL. Output: the DLLs `slirp-0.dll` needs, `libslirp.lib` for crosvm, the licence texts, the
  exact source archives that were built (to publish with a release pack: LGPL-2.1 section 6) and `libslirp.json`.

.EXAMPLE
  ./build.ps1 -Work C:\work\libslirp -Out C:\work\libslirp-out
#>
param(
    [Parameter(Mandatory)] [string] $Work,   # work folder: tools, the meson project with its downloads, the build
    [Parameter(Mandatory)] [string] $Out     # output folder (must not exist or be empty)
)
$ErrorActionPreference = "Stop"
$Here = $PSScriptRoot
# Build tools from PyPI, pinned by version and wheel hash.
$Tools = @(
    "meson==1.12.1 --hash=sha256:930bc7542cbd9f57009e182fd014eba48cf1a0180a7b9006d2d32d8f168d8b02",
    "ninja==1.13.2 --hash=sha256:1293f4078278b70d0ee4b6cc8f3a9e030656c9b2f59909970343c4fe76070118"
)
# GLib: only what libslirp's use of glib-2.0 needs; no tests, documentation, translations or tracing.
$GlibOptions = @(
    "-Dglib:tests=false", "-Dglib:installed_tests=false", "-Dglib:introspection=disabled", "-Dglib:nls=disabled",
    "-Dglib:man-pages=disabled", "-Dglib:documentation=false", "-Dglib:sysprof=disabled", "-Dglib:dtrace=disabled",
    "-Dglib:systemtap=disabled", "-Dglib:libelf=disabled", "-Dglib:glib_debug=disabled"
)

if ((Test-Path $Out) -and (Get-ChildItem $Out -Force | Select-Object -First 1)) { throw "$Out is not empty" }
New-Item -ItemType Directory -Force $Work, $Out | Out-Null

$venv = Join-Path $Work "tools"
$requirements = Join-Path $Work "requirements.txt"
[IO.File]::WriteAllLines($requirements, $Tools)
if (-not (Test-Path (Join-Path $venv "Scripts\meson.exe"))) {
    python -m venv $venv
    if ($LASTEXITCODE -ne 0) { throw "python -m venv failed" }
    & (Join-Path $venv "Scripts\python.exe") -m pip install --quiet --disable-pip-version-check --require-hashes `
        --only-binary ":all:" -r $requirements
    if ($LASTEXITCODE -ne 0) { throw "installing meson / ninja failed" }
}
$meson = Join-Path $venv "Scripts\meson.exe"

# The meson project is a copy of this folder: meson downloads and unpacks the subprojects next to their wraps (GLib's
# own wraps, pinned by SHA-256 in its release, are promoted to the project by meson).
$project = Join-Path $Work "project"
New-Item -ItemType Directory -Force (Join-Path $project "subprojects") | Out-Null
Copy-Item (Join-Path $Here "meson.build") $project -Force
Copy-Item (Join-Path $Here "subprojects\*.wrap") (Join-Path $project "subprojects") -Force

$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw "Visual Studio C++ build tools not found" }
$vcvars = Join-Path $vs "VC\Auxiliary\Build\vcvars64.bat"

# The DLLs name no folder of this computer: `__FILE__` is cut (/d1trimfile) and GLib keeps the prefix below, so the files
# are installed under the stage folder.
$build = Join-Path $Work "build"
$stage = Join-Path $Work "stage"
if (Test-Path $build) { Remove-Item -Recurse -Force $build }
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
$setup = "`"$meson`" setup `"$build`" `"$project`" --buildtype=release -Ddefault_library=shared -Db_vscrt=md " +
         "--prefix=$($env:SystemDrive)/libslirp `"-Dc_args=/d1trimfile:$project`" $($GlibOptions -join ' ')"
$compile = "`"$meson`" compile -C `"$build`" && `"$meson`" install -C `"$build`" --destdir `"$stage`" --quiet"
# Tools write progress to stderr (git, meson); with a redirected stream Windows PowerShell turns that into
# errors, so only the exit code decides here.
$ErrorActionPreference = "Continue"
cmd /c "call `"$vcvars`" >nul 2>&1 && set CC=cl&& $setup && $compile"
$code = $LASTEXITCODE
$ErrorActionPreference = "Stop"
if ($code -ne 0) { throw "libslirp build failed ($code)" }

& python (Join-Path $Here "collect.py") --project $project --stage (Join-Path $stage "libslirp") --build $build --out $Out --tools $requirements
if ($LASTEXITCODE -ne 0) { throw "collecting the output failed ($LASTEXITCODE)" }
Write-Host "libslirp: $Out"
