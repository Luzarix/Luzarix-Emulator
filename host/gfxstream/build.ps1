# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
<#
.SYNOPSIS
  Builds the gfxstream host backend for Windows (gfxstream_backend.dll + .lib) at the pinned commit.

.DESCRIPTION
  Ninja + clang-cl with the Visual Studio C++ libraries and Windows SDK (vcvars64), CMake and Ninja from the
  Visual Studio installation. See README.md in this folder.

.EXAMPLE
  ./build.ps1 -Source D:\work\gfxstream -Out D:\work\gfxstream-out -Llvm "C:\Program Files\LLVM\bin"
#>
param(
    [Parameter(Mandatory)] [string] $Source,   # gfxstream checkout (cloned at the pinned commit when missing)
    [Parameter(Mandatory)] [string] $Out,      # build folder
    [Parameter(Mandatory)] [string] $Llvm,     # folder with clang-cl.exe, lld-link.exe, llvm-lib.exe, llvm-rc.exe
    [int] $Jobs = 0
)
$ErrorActionPreference = "Stop"
$Commit = "d13e5bf96b75fd98e2c42a4c269cc86cde543bfb"
$Repository = "https://github.com/google/gfxstream"

if (-not (Test-Path (Join-Path $Source ".git"))) {
    git init -q $Source
    git -C $Source config core.autocrlf false
    git -C $Source fetch -q --depth 1 $Repository $Commit
    git -C $Source checkout -q FETCH_HEAD
}
$head = git -C $Source rev-parse HEAD
if ($head -ne $Commit) { throw "gfxstream at $head, expected $Commit" }

# git, CMake and Ninja write to stderr also when all is well; with a redirected stream Windows PowerShell turns that into
# errors, so from here on only the exit codes decide.
$ErrorActionPreference = "Continue"
# Luzarix patches (patches/*.patch, in order); a patch already in the tree is skipped. A release is built from a fresh
# checkout: in a tree with every patch, an early one can no longer be told from a missing one.
foreach ($patch in Get-ChildItem (Join-Path $PSScriptRoot "patches") -Filter *.patch | Sort-Object Name) {
    git -C $Source apply --check --ignore-whitespace $patch.FullName 2>$null
    if ($LASTEXITCODE -eq 0) {
        git -C $Source apply --ignore-whitespace $patch.FullName
        if ($LASTEXITCODE -ne 0) { throw "patch $($patch.Name) failed" }
        Write-Host "applied $($patch.Name)"
    } else {
        git -C $Source apply --check --reverse --ignore-whitespace $patch.FullName 2>$null
        if ($LASTEXITCODE -ne 0) { throw "patch $($patch.Name) does not apply" }
    }
}

$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw "Visual Studio C++ build tools not found" }
$vcvars = Join-Path $vs "VC\Auxiliary\Build\vcvars64.bat"
$cmakeBin = Join-Path $vs "Common7\IDE\CommonExtensions\Microsoft\CMake"
$cmake = Join-Path $cmakeBin "CMake\bin\cmake.exe"
$ninja = (Join-Path $cmakeBin "Ninja\ninja.exe") -replace "\\", "/"
$tool = { param($name) ((Join-Path $Llvm $name) -replace "\\", "/") }

$configure = @(
    "`"$cmake`"", "-S", "`"$Source`"", "-B", "`"$Out`"", "-G", "Ninja", "-DCMAKE_MAKE_PROGRAM=`"$ninja`"",
    "-DCMAKE_BUILD_TYPE=Release",
    "-DCMAKE_C_COMPILER=`"$(& $tool clang-cl.exe)`"", "-DCMAKE_CXX_COMPILER=`"$(& $tool clang-cl.exe)`"",
    "-DCMAKE_LINKER=`"$(& $tool lld-link.exe)`"", "-DCMAKE_AR=`"$(& $tool llvm-lib.exe)`"",
    "-DCMAKE_RC_COMPILER=`"$(& $tool llvm-rc.exe)`"", "-DCMAKE_MT=`"$(& $tool llvm-mt.exe)`"",
    "-DDEPENDENCY_RESOLUTION=SYSTEM", "-DBUILD_STANDALONE=ON", "-Wno-dev",
    "`"-DCMAKE_PROJECT_INCLUDE=$(Join-Path $PSScriptRoot 'source-names.cmake')`""
) -join " "
$jobsArg = if ($Jobs -gt 0) { "-j $Jobs" } else { "" }
$build = "`"$ninja`" -C `"$Out`" $jobsArg gfxstream_backend"

cmd /c "call `"$vcvars`" >nul 2>&1 && $configure && $build"
if ($LASTEXITCODE -ne 0) { throw "gfxstream build failed ($LASTEXITCODE)" }
Write-Host "gfxstream_backend.dll: $(Join-Path $Out 'gfxstream_backend.dll')"
Write-Host "import library (GFXSTREAM_PATH for crosvm): $(Join-Path $Out 'host')"
