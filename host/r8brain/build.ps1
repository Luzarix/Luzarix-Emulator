# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
<#
.SYNOPSIS
  Builds r8Brain.dll (release, release C runtime) from r8brain-free-src at the pinned commit.

.DESCRIPTION
  crosvm's Windows audio device resamples through r8brain (`win_audio/src/r8brain_sys`, C functions of r8bsrc.h).
  The prebuilt `r8Brain.dll` that crosvm downloads is a debug build (it needs `ucrtbased.dll`, which is not
  redistributable). This script compiles the same wrapper (`DLL/r8bsrc.cpp`) and `r8bbase.cpp` with MSVC
  (/O2 /MD): the exports are the same C functions (plus `r8b_inlen`), so the crosvm binary links and runs
  unchanged. See README.md in this folder.

.EXAMPLE
  ./build.ps1 -Source D:\work\r8brain -Out D:\work\r8brain-out
#>
param(
    [Parameter(Mandatory)] [string] $Source,   # r8brain-free-src checkout (fetched at the pinned commit when missing)
    [Parameter(Mandatory)] [string] $Out       # output folder: r8Brain.dll, r8Brain.lib, LICENSE
)
$ErrorActionPreference = "Stop"
$Commit = "3c930bf6825c0cfea4a813210c83b1a650c820b5"   # tag version-6.5
$Repository = "https://github.com/avaneev/r8brain-free-src"

if (-not (Test-Path (Join-Path $Source ".git"))) {
    git init -q $Source
    git -C $Source config core.autocrlf false
    git -C $Source fetch -q --depth 1 $Repository $Commit
    git -C $Source checkout -q FETCH_HEAD
}
$head = git -C $Source rev-parse HEAD
if ($head -ne $Commit) { throw "r8brain-free-src at $head, expected $Commit" }

$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw "Visual Studio C++ build tools not found" }
$vcvars = Join-Path $vs "VC\Auxiliary\Build\vcvars64.bat"

New-Item -ItemType Directory -Force $Out | Out-Null
$sources = "`"$(Join-Path $Source 'DLL\r8bsrc.cpp')`" `"$(Join-Path $Source 'r8bbase.cpp')`""
$compile = "cl /nologo /O2 /MD /EHsc /DNDEBUG /LD /I`"$Source`" /Fo`"$Out\\`" /Fe`"$Out\r8Brain.dll`" $sources /link /DLL /OUT:`"$Out\r8Brain.dll`""
cmd /c "call `"$vcvars`" >nul 2>&1 && $compile"
if ($LASTEXITCODE -ne 0) { throw "r8brain build failed ($LASTEXITCODE)" }
Remove-Item (Join-Path $Out "*.obj"), (Join-Path $Out "*.exp") -Force
Copy-Item (Join-Path $Source "LICENSE") (Join-Path $Out "LICENSE") -Force
Write-Host "r8Brain.dll: $(Join-Path $Out 'r8Brain.dll')"
