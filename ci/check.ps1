# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
<#
.SYNOPSIS
    Runs every local check of the Luzarix Emulator repository.

.DESCRIPTION
    rustfmt, clippy (Windows and the macOS target), build, unit tests (nextest + doc tests), cargo-deny,
    go vet + tests of host/netstack, code rules (ci/check_code_rules.py), licence headers (ci/spdx.py), the public tree (ci/public_tree.py), Python tests (schemas, contracts, check scripts), the TypeScript client, actionlint.
    The same script runs in GitHub Actions on windows-latest.

.PARAMETER Coverage
    Also measure coverage with cargo-llvm-cov (summary in the console, lcov.info in the target dir).

.PARAMETER Fuzz
    Also build every fuzz target (needs the nightly toolchain and cargo-fuzz).

.EXAMPLE
    powershell -NoProfile -File ci/check.ps1
#>
param(
    [switch]$Coverage,
    [switch]$Fuzz
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$vmm = Join-Path $repo 'vmm'
$script:failed = @()
$script:skipped = @()

function Invoke-Step {
    param([string]$Name, [string]$Directory, [scriptblock]$Command)
    Write-Host "==> $Name" -ForegroundColor Cyan
    Push-Location $Directory
    try {
        $global:LASTEXITCODE = 0
        & $Command
        if ($LASTEXITCODE -ne 0) {
            $script:failed += $Name
            Write-Host "FAILED: $Name (exit code $LASTEXITCODE)" -ForegroundColor Red
        }
    }
    finally {
        Pop-Location
    }
}

function Test-Tool {
    param([string]$Name)
    return [bool](Get-Command $Name -ErrorAction SilentlyContinue)
}

function Skip-Step {
    param([string]$Name, [string]$Reason)
    $script:skipped += "$Name ($Reason)"
    Write-Host "==> $Name skipped: $Reason" -ForegroundColor Yellow
}

$python = if (Test-Tool 'python') { 'python' } else { 'python3' }

Invoke-Step 'rustfmt' $vmm { cargo fmt --all --check }
Invoke-Step 'clippy (host)' $vmm { cargo clippy --workspace --all-targets --locked -- -D warnings }
# luz-benches is left out: criterion builds C code (alloca), which needs the macOS toolchain.
Invoke-Step 'clippy (aarch64-apple-darwin)' $vmm {
    cargo clippy --workspace --exclude luz-benches --all-targets --locked --target aarch64-apple-darwin -- -D warnings
}
Invoke-Step 'build' $vmm { cargo build --workspace --locked }
Invoke-Step 'unit tests' $vmm { cargo nextest run --workspace --locked --profile ci --no-tests=pass }
Invoke-Step 'doc tests' $vmm { cargo test --workspace --locked --doc --quiet }
# One policy (deny.toml at the root) for every Rust workspace; the a1-digitalis bench is a spike, never shipped.
$denyConfig = Join-Path $repo 'deny.toml'
foreach ($workspace in 'vmm', 'vmm/fuzz', 'apps/manager/src-tauri', 'rom/packages/luzarix-agent/agentd',
        'rom/packages/luzarix-binfmt') {
    $manifest = Join-Path $repo "$workspace/Cargo.toml"
    Invoke-Step "cargo-deny ($workspace)" $repo { cargo deny --manifest-path $manifest --config $denyConfig --locked check }
}
$netstack = Join-Path $repo 'host/netstack'
if (Get-Command 'go' -ErrorAction SilentlyContinue) {
    Invoke-Step 'go vet (host/netstack)' $netstack { go vet -buildvcs=false ./... }
    Invoke-Step 'go tests (host/netstack)' $netstack { go test -buildvcs=false -count=1 ./... }
} else {
    Skip-Step 'go (host/netstack)' 'Go is not installed'
}
Invoke-Step 'code rules' $repo { & $python ci/check_code_rules.py }
Invoke-Step 'licence headers' $repo { & $python ci/spdx.py }
Invoke-Step 'public tree' $repo { & $python ci/public_tree.py }
Invoke-Step 'python tests' $repo { & $python -m pytest tests -q }
# The TypeScript client; its development tools are installed once from the lock file.
$typescript = Join-Path $repo 'clients/typescript'
if (Test-Tool 'npm') {
    if ($env:CI -or -not (Test-Path (Join-Path $typescript 'node_modules'))) {
        Invoke-Step 'typescript client (tools)' $typescript { npm ci --ignore-scripts --no-audit --no-fund }
    }
    Invoke-Step 'typescript client' $typescript { npm test }
} else {
    Skip-Step 'typescript client' 'Node is not installed'
}

# The dev root (ADR 0025): LUZARIX_DEV_ROOT, else dev_root in host/runtime/local.json, else ~/LuzarixDev.
$devRoot = $env:LUZARIX_DEV_ROOT
$localSettings = Join-Path $repo 'host/runtime/local.json'
if (-not $devRoot -and (Test-Path $localSettings)) { $devRoot = (Get-Content $localSettings -Raw | ConvertFrom-Json).dev_root }
if (-not $devRoot) { $devRoot = Join-Path $HOME 'LuzarixDev' }
$devActionlint = Join-Path $devRoot 'tools/actionlint.exe'
$actionlint = Get-Command 'actionlint' -ErrorAction SilentlyContinue
if (-not $actionlint -and (Test-Path $devActionlint)) {
    $actionlint = Get-Item $devActionlint
}
if ($actionlint) {
    $actionlintPath = if ($actionlint.Source) { $actionlint.Source } else { $actionlint.FullName }
    Invoke-Step 'actionlint' $repo { & $actionlintPath }
}
else {
    Skip-Step 'actionlint' "not installed (PATH or $devActionlint)"
}

if ($Coverage) {
    Invoke-Step 'coverage' $vmm { cargo llvm-cov nextest --workspace --locked --no-tests=pass --summary-only }
}

if ($Fuzz) {
    if (Test-Path (Join-Path $vmm 'fuzz/Cargo.toml')) {
        Invoke-Step 'fuzz build' (Join-Path $vmm 'fuzz') { cargo +nightly fuzz build }
    }
    else {
        Skip-Step 'fuzz build' 'no fuzz targets yet'
    }
}

Write-Host ''
foreach ($step in $script:skipped) { Write-Host "skipped: $step" -ForegroundColor Yellow }
if ($script:failed.Count -gt 0) {
    Write-Host ("FAILED: " + ($script:failed -join ', ')) -ForegroundColor Red
    exit 1
}
Write-Host 'All checks passed.' -ForegroundColor Green
exit 0
