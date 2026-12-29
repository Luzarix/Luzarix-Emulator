# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
<#
.SYNOPSIS
  Builds SwiftShader's Vulkan library (`vk_swiftshader.dll`, the `host-cpu` graphics mode) at the pinned commit.

.DESCRIPTION
  The runtime pack carries SwiftShader in `lib64/vulkan/` (ADR 0018). ADR 0019: no prebuilt (until now the library
  of a Chrome for Testing download); this recipe builds it with MSVC, CMake and Ninja of the Visual Studio build
  tools: the Vulkan ICD only (no tests, benchmarks, examples or debugger), JIT back-end LLVM 10 of SwiftShader's own
  tree, so no git submodule is fetched. Output: `vk_swiftshader.dll`, `vk_swiftshader_icd.json`, the licence texts of
  SwiftShader and of the parts linked in (`licenses/`), and `swiftshader.json` (commit, options, compiler, SHA-256),
  the stamp `build_pack.py` requires. See README.md in this folder.

.EXAMPLE
  ./build.ps1 -Source H:\work\swiftshader -Build H:\work\swiftshader-build -Out H:\work\swiftshader-out
#>
param(
    [Parameter(Mandatory)] [string] $Source,   # SwiftShader checkout (fetched at the pinned commit when missing)
    [Parameter(Mandatory)] [string] $Build,    # build folder (large: ~5 GB)
    [Parameter(Mandatory)] [string] $Out,      # output folder (must not exist or be empty)
    [int] $Jobs = 3
)
$ErrorActionPreference = "Stop"
$Commit = "8c473a111d30c193683b93600b6f571940800d08"   # master of 2026-12-17
$Repository = "https://swiftshader.googlesource.com/SwiftShader"
$Options = @(
    "-DCMAKE_BUILD_TYPE=Release", "-DSWIFTSHADER_BUILD_TESTS=OFF", "-DSWIFTSHADER_BUILD_BENCHMARKS=OFF",
    "-DSWIFTSHADER_BUILD_PVR=OFF", "-DSWIFTSHADER_WARNINGS_AS_ERRORS=OFF", "-DREACTOR_BACKEND=LLVM",
    "-DSWIFTSHADER_USE_GROUP_SOURCES=OFF"
)
# gfxstream maps device memory into the VM by pages: SwiftShader's own libraries are built with page-aligned device
# memory (page-aligned.cmake; its default is 256 bytes).
$Include = Join-Path $PSScriptRoot "page-aligned.cmake"
# Licence texts of what the library links in: SwiftShader, its JIT (LLVM 10, the CMake default on x86_64), its task
# scheduler (marl), the SPIR-V optimiser and headers, the ASTC decoder.
$Licenses = [ordered]@{
    "SwiftShader" = "LICENSE.txt"; "LLVM" = "third_party/llvm-10.0/LICENSE.TXT"; "marl" = "third_party/marl/LICENSE";
    "SPIRV-Tools" = "third_party/SPIRV-Tools/LICENSE"; "SPIRV-Headers" = "third_party/SPIRV-Headers/LICENSE";
    "astc-encoder" = "third_party/astc-encoder/LICENSE.txt"
}

if ((Test-Path $Out) -and (Get-ChildItem $Out -Force | Select-Object -First 1)) { throw "$Out is not empty" }
if (-not (Test-Path (Join-Path $Source ".git"))) {
    git init -q $Source
    git -C $Source config core.autocrlf false
    git -C $Source fetch -q --depth 1 $Repository $Commit
    git -C $Source checkout -q FETCH_HEAD
}
$head = git -C $Source rev-parse HEAD
if ($head -ne $Commit) { throw "SwiftShader at $head, expected $Commit" }

$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw "Visual Studio C++ build tools not found" }
$vcvars = Join-Path $vs "VC\Auxiliary\Build\vcvars64.bat"
$cmake = Join-Path $vs "Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe"
$ninja = Join-Path $vs "Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja\ninja.exe"

$configure = "`"$cmake`" -S `"$Source`" -B `"$Build`" -G Ninja -DCMAKE_MAKE_PROGRAM=`"$ninja`" " +
             "-DCMAKE_C_COMPILER=cl -DCMAKE_CXX_COMPILER=cl `"-DCMAKE_PROJECT_SwiftShader_INCLUDE=$Include`" $($Options -join ' ')"
$compile = "`"$ninja`" -C `"$Build`" -j $Jobs vk_swiftshader"
# Build tools write progress to stderr; with a redirected stream Windows PowerShell turns that into errors.
$ErrorActionPreference = "Continue"
cmd /c "call `"$vcvars`" >nul 2>&1 && $configure && $compile"
$code = $LASTEXITCODE
$ErrorActionPreference = "Stop"
if ($code -ne 0) { throw "SwiftShader build failed ($code)" }

New-Item -ItemType Directory -Force $Out | Out-Null
foreach ($name in "vk_swiftshader.dll", "vk_swiftshader_icd.json") {
    $file = Get-ChildItem -Path $Build -Recurse -Filter $name | Select-Object -First 1
    if (-not $file) { throw "$name not found in $Build" }
    Copy-Item $file.FullName (Join-Path $Out $name) -Force
}
$licenseOut = Join-Path $Out "licenses"
foreach ($component in $Licenses.Keys) {
    $target = Join-Path $licenseOut $component
    New-Item -ItemType Directory -Force $target | Out-Null
    Copy-Item (Join-Path $Source $Licenses[$component]) $target -Force
}
# The compiler CMake found, without the machine's paths: "MSVC cl <version> (toolset <MSVC folder version>)".
$probe = Get-ChildItem (Join-Path $Build "CMakeFiles") -Recurse -Filter "CMakeCXXCompiler.cmake" | Select-Object -First 1
$probeText = Get-Content $probe.FullName -Raw
$clVersion = [regex]::Match($probeText, 'set\(CMAKE_CXX_COMPILER_VERSION "([^"]+)"\)').Groups[1].Value
$toolset = [regex]::Match($probeText, 'set\(CMAKE_CXX_COMPILER "[^"]*/MSVC/([^/"]+)/').Groups[1].Value
$compiler = "MSVC cl $clVersion (toolset $toolset)"
$dll = Join-Path $Out "vk_swiftshader.dll"
$stamp = [ordered]@{
    commit = $Commit; repository = $Repository; options = $Options; defines = @("SWIFTSHADER_DEVICE_MEMORY_ALLOCATION_ALIGNMENT=4096"); compiler = $compiler
    files = @(foreach ($name in "vk_swiftshader.dll", "vk_swiftshader_icd.json") {
        [ordered]@{ name = $name; sha256 = (Get-FileHash -Algorithm SHA256 (Join-Path $Out $name)).Hash.ToLower() } })
    licenses = @($Licenses.Keys)
}
[IO.File]::WriteAllText((Join-Path $Out "swiftshader.json"), ($stamp | ConvertTo-Json -Depth 4) + "`n")
Write-Host "SwiftShader: $dll"
