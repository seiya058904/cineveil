<#
.SYNOPSIS
    Reproducible Windows performance benchmark harness for Cineveil.
.DESCRIPTION
    Measures release binary size, multi-round startup/UI-ready/first-frame latency
    (median & p95), and full process-tree memory & CPU consumption (explicitly
    separating cineveil-app.exe from msedgewebview2.exe child processes) across:
      - Idle Home screen
      - Paused 4K HEVC 10-bit video
      - Sustained 4K HEVC 10-bit playback (with HUD auto-hidden)
#>
param(
    [string]$ExePath = ".\target\release\cineveil-app.exe",
    [Parameter(Mandatory = $true)]
    [string]$Media4kPath,
    [int]$StartupRounds = 5,
    [string]$OutJson = ""
)

$ErrorActionPreference = "Stop"
$exe = (Resolve-Path $ExePath).Path
$media4k = (Resolve-Path $Media4kPath).Path
$exeBytes = (Get-Item $exe).Length

Write-Host ("Cineveil release binary: {0:N0} bytes ({1:F2} MiB)" -f $exeBytes, ($exeBytes / 1MB))

function Get-Percentile($values, $p) {
    $sorted = @($values | Sort-Object)
    if ($sorted.Count -eq 0) { return 0.0 }
    $idx = [math]::Ceiling(($p / 100.0) * $sorted.Count) - 1
    if ($idx -lt 0) { $idx = 0 }
    if ($idx -ge $sorted.Count) { $idx = $sorted.Count - 1 }
    return [math]::Round([double]$sorted[$idx], 2)
}

function Get-TreeMetrics($rootPid) {
    $all = Get-CimInstance Win32_Process -Filter "Name='cineveil-app.exe' OR Name='cineveil.exe' OR Name='msedgewebview2.exe'"
    $byPid = @{}
    $byParent = @{}
    foreach ($p in $all) {
        $pidInt = [int]$p.ProcessId
        $byPid[$pidInt] = $p
        $pp = [int]$p.ParentProcessId
        if (-not $byParent.ContainsKey($pp)) { $byParent[$pp] = @() }
        $byParent[$pp] += $p
    }
    $visited = @{}
    $queue = New-Object System.Collections.Queue
    $queue.Enqueue([int]$rootPid)
    $desc = @()
    while ($queue.Count -gt 0) {
        $cur = $queue.Dequeue()
        if ($visited.ContainsKey($cur)) { continue }
        $visited[$cur] = $true
        $procObj = $byPid[$cur]
        if (-not $procObj) { continue }
        $desc += $procObj
        if ($byParent.ContainsKey($cur)) {
            foreach ($c in $byParent[$cur]) {
                # Guard against Windows PID reuse misattributing unrelated older processes.
                if ($null -eq $procObj.CreationDate -or $null -eq $c.CreationDate -or $c.CreationDate -ge $procObj.CreationDate) {
                    $queue.Enqueue([int]$c.ProcessId)
                }
            }
        }
    }
    $appWs = 0L; $appPriv = 0L; $appCpuMs = 0.0
    $wvCount = 0; $wvWs = 0L; $wvPriv = 0L; $wvCpuMs = 0.0
    foreach ($p in $desc) {
        $gp = Get-Process -Id $p.ProcessId -ErrorAction SilentlyContinue
        if (-not $gp) { continue }
        $ws = [int64]$gp.WorkingSet64
        $priv = [int64]$gp.PrivateMemorySize64
        $cpu = try { $gp.TotalProcessorTime.TotalMilliseconds } catch { 0.0 }
        if ([int]$p.ProcessId -eq [int]$rootPid) {
            $appWs = $ws; $appPriv = $priv; $appCpuMs = $cpu
        } else {
            $wvCount += 1; $wvWs += $ws; $wvPriv += $priv; $wvCpuMs += $cpu
        }
    }
    [pscustomobject]@{
        app_ws_mb = [math]::Round($appWs / 1MB, 2)
        app_priv_mb = [math]::Round($appPriv / 1MB, 2)
        app_cpu_ms = [math]::Round($appCpuMs, 1)
        wv_procs = $wvCount
        wv_ws_mb = [math]::Round($wvWs / 1MB, 2)
        wv_priv_mb = [math]::Round($wvPriv / 1MB, 2)
        wv_cpu_ms = [math]::Round($wvCpuMs, 1)
        total_ws_mb = [math]::Round(($appWs + $wvWs) / 1MB, 2)
        total_priv_mb = [math]::Round(($appPriv + $wvPriv) / 1MB, 2)
    }
}

Write-Host "=== Startup & First-Frame Latency ($StartupRounds rounds on 4K HEVC) ==="
$initList = @(); $uiReadyList = @(); $firstFrameList = @(); $startupFailures = 0
for ($i = 1; $i -le $StartupRounds; $i++) {
    $out = & $exe --portable --mute-audio --file $media4k --auto-exit 2 2>&1 | Out-String
    if ($out -match "CINEVEIL_TIMING init_ms=([0-9\.]+) ui_ready_ms=([0-9\.-]+) first_frame_ms=([0-9\.-]+) ui_ipc_pushes=(\d+)") {
        $initV = [double]$Matches[1]
        $uiV = [double]$Matches[2]
        $ffV = [double]$Matches[3]
        $initList += $initV
        if ($uiV -gt 0) { $uiReadyList += $uiV }
        if ($ffV -gt 0) { $firstFrameList += $ffV }
        Write-Host ("  Round {0}: init={1}ms ui_ready={2}ms first_frame={3}ms ipc_pushes={4}" -f $i, $initV, $uiV, $ffV, $Matches[4])
    } else {
        $startupFailures += 1
        Write-Host ("  Round {0}: MISSING_TIMING" -f $i)
    }
}

Write-Host "=== Scenario A: Idle Home (9s) ==="
$pIdle = Start-Process -FilePath $exe -ArgumentList @("--portable", "--mute-audio", "--auto-exit", "9") -PassThru -NoNewWindow
Start-Sleep -Milliseconds 2500
$idleStart = Get-TreeMetrics $pIdle.Id
Start-Sleep -Milliseconds 5500
$idleEnd = Get-TreeMetrics $pIdle.Id
$pIdle.WaitForExit()
$idleDeltaAppCpu = [math]::Round([math]::Max(0.0, $idleEnd.app_cpu_ms - $idleStart.app_cpu_ms), 1)
$idleDeltaWvCpu = [math]::Round([math]::Max(0.0, $idleEnd.wv_cpu_ms - $idleStart.wv_cpu_ms), 1)
Write-Host ("Idle Home 5.5s window: app_cpu_delta={0}ms wv_cpu_delta={1}ms app_ws={2}MB wv_ws={3}MB (wv_procs={4}) total_ws={5}MB total_priv={6}MB" -f $idleDeltaAppCpu, $idleDeltaWvCpu, $idleEnd.app_ws_mb, $idleEnd.wv_ws_mb, $idleEnd.wv_procs, $idleEnd.total_ws_mb, $idleEnd.total_priv_mb)

Write-Host "=== Scenario B: Paused 4K HEVC (10s) ==="
$pPause = Start-Process -FilePath $exe -ArgumentList @("--portable", "--mute-audio", "--file", $media4k, "--pause-at-ms", "1500", "--auto-exit", "10") -PassThru -NoNewWindow
Start-Sleep -Milliseconds 3000
$pauseStart = Get-TreeMetrics $pPause.Id
Start-Sleep -Milliseconds 6000
$pauseEnd = Get-TreeMetrics $pPause.Id
$pPause.WaitForExit()
$pauseDeltaAppCpu = [math]::Round([math]::Max(0.0, $pauseEnd.app_cpu_ms - $pauseStart.app_cpu_ms), 1)
$pauseDeltaWvCpu = [math]::Round([math]::Max(0.0, $pauseEnd.wv_cpu_ms - $pauseStart.wv_cpu_ms), 1)
Write-Host ("Paused 4K 6.0s window: app_cpu_delta={0}ms wv_cpu_delta={1}ms app_ws={2}MB wv_ws={3}MB total_ws={4}MB total_priv={5}MB" -f $pauseDeltaAppCpu, $pauseDeltaWvCpu, $pauseEnd.app_ws_mb, $pauseEnd.wv_ws_mb, $pauseEnd.total_ws_mb, $pauseEnd.total_priv_mb)

Write-Host "=== Scenario C: Sustained 4K HEVC 10-bit Playback (14s, HUD auto-hidden) ==="
$pPlay = Start-Process -FilePath $exe -ArgumentList @("--portable", "--mute-audio", "--file", $media4k, "--auto-exit", "14") -PassThru -NoNewWindow
Start-Sleep -Milliseconds 5000
$playStart = Get-TreeMetrics $pPlay.Id
Start-Sleep -Milliseconds 8000
$playEnd = Get-TreeMetrics $pPlay.Id
$pPlay.WaitForExit()
$playDeltaAppCpu = [math]::Round([math]::Max(0.0, $playEnd.app_cpu_ms - $playStart.app_cpu_ms), 1)
$playDeltaWvCpu = [math]::Round([math]::Max(0.0, $playEnd.wv_cpu_ms - $playStart.wv_cpu_ms), 1)
Write-Host ("Playing 4K (HUD hidden) 8.0s window: app_cpu_delta={0}ms wv_cpu_delta={1}ms app_ws={2}MB wv_ws={3}MB total_ws={4}MB total_priv={5}MB" -f $playDeltaAppCpu, $playDeltaWvCpu, $playEnd.app_ws_mb, $playEnd.wv_ws_mb, $playEnd.total_ws_mb, $playEnd.total_priv_mb)

$result = [pscustomobject]@{
    label = "after_optimization"
    exe_bytes = $exeBytes
    startup = [pscustomobject]@{
        rounds = $StartupRounds
        failures = $startupFailures
        init_median_ms = Get-Percentile $initList 50
        init_p95_ms = Get-Percentile $initList 95
        ui_ready_median_ms = Get-Percentile $uiReadyList 50
        ui_ready_p95_ms = Get-Percentile $uiReadyList 95
        first_frame_median_ms = Get-Percentile $firstFrameList 50
        first_frame_p95_ms = Get-Percentile $firstFrameList 95
    }
    idle_home = [pscustomobject]@{ window_s = 5.5; app_cpu_delta_ms = $idleDeltaAppCpu; wv_cpu_delta_ms = $idleDeltaWvCpu; end = $idleEnd }
    paused_4k = [pscustomobject]@{ window_s = 6.0; app_cpu_delta_ms = $pauseDeltaAppCpu; wv_cpu_delta_ms = $pauseDeltaWvCpu; end = $pauseEnd }
    playing_4k_hidden = [pscustomobject]@{ window_s = 8.0; app_cpu_delta_ms = $playDeltaAppCpu; wv_cpu_delta_ms = $playDeltaWvCpu; end = $playEnd }
}

Write-Host ("Startup Summary (failures={6}) -> init median={0}ms p95={1}ms | ui_ready median={2}ms p95={3}ms | first_frame median={4}ms p95={5}ms" -f `
    $result.startup.init_median_ms, $result.startup.init_p95_ms, `
    $result.startup.ui_ready_median_ms, $result.startup.ui_ready_p95_ms, `
    $result.startup.first_frame_median_ms, $result.startup.first_frame_p95_ms, $startupFailures)

if ($OutJson -ne "") {
    $result | ConvertTo-Json -Depth 6 | Set-Content -Path $OutJson -Encoding UTF8
    Write-Host "Saved benchmark JSON -> $OutJson"
}
