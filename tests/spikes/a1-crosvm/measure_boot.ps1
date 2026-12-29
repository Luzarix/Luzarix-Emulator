# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
# Spike measurement: boot time to sys.boot_completed, then idle CPU and memory of all crosvm processes.
param([int]$Seconds = 240, [int]$IdleSeconds = 60, [int]$SettleSeconds = 20)
$ErrorActionPreference = 'Stop'
$devRoot = if ($env:LUZARIX_DEV_ROOT) { $env:LUZARIX_DEV_ROOT } else { Join-Path $HOME 'LuzarixDev' }   # ADR 0025
$spike = Join-Path $devRoot 'spike\cf-16968706'
$serial = Join-Path $spike 'serial.log'
Remove-Item $serial -ErrorAction SilentlyContinue
$start = Get-Date
$run = Start-Process -FilePath (Join-Path $env:ProgramFiles 'Git\bin\bash.exe') -ArgumentList "$PSScriptRoot/run2.sh $Seconds pci0000:00/0000:00:01.0" -PassThru -WindowStyle Hidden
$booted = $null
while (((Get-Date) - $start).TotalSeconds -lt ($Seconds - $IdleSeconds - $SettleSeconds)) {
    if ((Test-Path $serial) -and (Select-String -Path $serial -Pattern 'processing action \(sys.boot_completed=1\)' -Quiet)) {
        $booted = ((Get-Date) - $start).TotalSeconds
        break
    }
    Start-Sleep -Milliseconds 500
}
Start-Sleep -Seconds $SettleSeconds
$before = Get-Process crosvm | ForEach-Object { [pscustomobject]@{ Id = $_.Id; Cpu = $_.TotalProcessorTime.TotalSeconds } }
Start-Sleep -Seconds $IdleSeconds
$after = Get-Process crosvm
$cpu = 0.0
foreach ($p in $after) {
    $b = $before | Where-Object Id -eq $p.Id
    if ($b) { $cpu += $p.TotalProcessorTime.TotalSeconds - $b.Cpu }
}
$byProcess = foreach ($p in $after) { $b = $before | Where-Object Id -eq $p.Id; $cmd = (Get-CimInstance Win32_Process -Filter "ProcessId=$($p.Id)").CommandLine; $kind = if ($cmd -match '--type[= ](\w+)') { $Matches[1] } elseif ($cmd -match 'run-mp') { 'broker' } else { 'other' }; [pscustomobject]@{ kind = $kind; cpu_percent = [math]::Round(100 * ($p.TotalProcessorTime.TotalSeconds - $b.Cpu) / $IdleSeconds, 2); working_set_mib = [math]::Round($p.WorkingSet64 / 1MB); private_mib = [math]::Round($p.PrivateMemorySize64 / 1MB) } }
$private = ($after | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB
$working = ($after | Measure-Object WorkingSet64 -Sum).Sum / 1MB
[pscustomobject]@{
    boot_completed_s = if ($booted) { [math]::Round($booted, 1) } else { $null }
    idle_cpu_percent_of_one_core = [math]::Round(100 * $cpu / $IdleSeconds, 2)
    crosvm_processes = $after.Count
    private_mib = [math]::Round($private)
    working_set_mib = [math]::Round($working)
    processes = @($byProcess)
} | ConvertTo-Json
$run.WaitForExit()
