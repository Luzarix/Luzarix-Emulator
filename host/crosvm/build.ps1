# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
<#
.SYNOPSIS
  Builds crosvm.exe of the runtime pack from the patched working copy (README.md in this folder).

.DESCRIPTION
  A release build with every feature a device uses, linked with gfxstream (`../gfxstream/build.ps1`) and libslirp
  (`../libslirp/build.ps1`). The program names no folder of the building computer: they are replaced in the file names
  that Rust and MSVC keep.

.EXAMPLE
  ./build.ps1 -Source D:\work\crosvm -Target D:\work\crosvm-target -Protoc D:\work\protoc\bin\protoc.exe `
      -Gfxstream D:\work\gfxstream-out\host -Libslirp D:\work\libslirp-out
#>
param(
    [Parameter(Mandatory)] [string] $Source,      # crosvm working copy with the patches of this folder
    [Parameter(Mandatory)] [string] $Target,      # Cargo output folder
    [Parameter(Mandatory)] [string] $Protoc,      # protoc.exe 21.12
    [Parameter(Mandatory)] [string] $Gfxstream,   # folder with gfxstream_backend.lib
    [Parameter(Mandatory)] [string] $Libslirp,    # output of ../libslirp/build.ps1
    [int] $Jobs = 0
)
$ErrorActionPreference = "Stop"
$Features = "android-sparse,audio,balloon,crash_report,gfxstream,gpu,haxm,net,pvclock,qcow,slirp,stats,vulkan_display,whpx"

$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
$separator = [string][char]0x1f
# The last matching prefix wins, so the user's folder comes first.
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$($env:USERPROFILE)=home", "--remap-path-prefix=$cargoHome=cargo",
    "--remap-path-prefix=$Target=target", "--remap-path-prefix=$Source=crosvm", "-Clink-arg=/PDBALTPATH:%_PDB%"
) -join $separator
$env:CARGO_TARGET_DIR = $Target
$env:PROTOC = $Protoc
$env:GFXSTREAM_PATH = $Gfxstream
$env:LUZ_LIBSLIRP_DIR = $Libslirp

$arguments = @("build", "--release", "--locked", "--no-default-features", "--features", $Features)
if ($Jobs -gt 0) { $arguments += @("-j", $Jobs) }
# Cargo writes its progress to stderr, which a redirected Windows PowerShell turns into errors.
$ErrorActionPreference = "Continue"
Push-Location $Source
try { & cargo @arguments } finally { Pop-Location }
$code = $LASTEXITCODE
$ErrorActionPreference = "Stop"
if ($code -ne 0) { throw "crosvm build failed ($code)" }
Write-Host "crosvm.exe: $(Join-Path $Target 'release\crosvm.exe')"
