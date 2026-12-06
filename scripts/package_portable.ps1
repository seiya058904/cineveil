<#
.SYNOPSIS
    Assemble and optionally verify a self-contained Windows x64 Portable ZIP for Cineveil.
#>
param(
    [string]$Version = "0.1.0",
    [string]$LibMpvPath = ".\vendor\libmpv\libmpv-2.dll",
    [string]$OutDir = ".\release-out",
    [switch]$SkipBuild,
    [string]$VerifyCleanMedia = ""
)

$ErrorActionPreference = "Stop"

if (-not $SkipBuild) {
    Write-Host "=== Building release binary ==="
    cargo build --release --bin cineveil-app
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }
}

$exeSrc = (Resolve-Path ".\target\release\cineveil-app.exe").Path
if (-not (Test-Path $LibMpvPath)) {
    throw "libmpv-2.dll not found at $LibMpvPath (see docs/BUILD_AND_REPRODUCE.md)"
}
$dllSrc = (Resolve-Path $LibMpvPath).Path

$bundleName = "Cineveil-$Version-windows-x64-portable"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$outRoot = (Resolve-Path $OutDir).Path
$stageDir = Join-Path $outRoot $bundleName
$zipPath = Join-Path $outRoot "$bundleName.zip"
$sumsPath = Join-Path $outRoot "SHA256SUMS.txt"

# Clean previous staging files individually if present
if (Test-Path $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
if (Test-Path $stageDir) {
    Get-ChildItem -LiteralPath $stageDir -File | ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force }
} else {
    New-Item -ItemType Directory -Force -Path $stageDir | Out-Null
}

Copy-Item -LiteralPath $exeSrc -Destination (Join-Path $stageDir "cineveil.exe") -Force
Copy-Item -LiteralPath $dllSrc -Destination (Join-Path $stageDir "libmpv-2.dll") -Force
Copy-Item -LiteralPath ".\LICENSE" -Destination (Join-Path $stageDir "LICENSE") -Force
Copy-Item -LiteralPath ".\THIRD_PARTY_NOTICES.md" -Destination (Join-Path $stageDir "THIRD_PARTY_NOTICES.md") -Force
Copy-Item -LiteralPath ".\README.md" -Destination (Join-Path $stageDir "README.md") -Force
Copy-Item -LiteralPath ".\docs\USER_GUIDE.md" -Destination (Join-Path $stageDir "USER_GUIDE.md") -Force
[System.IO.File]::WriteAllText(
    (Join-Path $stageDir "portable.flag"),
    "Cineveil portable mode enabled: data is stored in ./data/`r`n",
    (New-Object System.Text.UTF8Encoding($false))
)

Write-Host "=== Compressing $bundleName.zip ==="
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory($stageDir, $zipPath, [System.IO.Compression.CompressionLevel]::Optimal, $true)

function Get-Sha256($filePath) {
    $sha = [System.Security.Cryptography.SHA256]::Create()
    $fs = [System.IO.File]::OpenRead($filePath)
    try {
        $hash = $sha.ComputeHash($fs)
        return ([System.BitConverter]::ToString($hash) -replace '-', '').ToLowerInvariant()
    } finally {
        $fs.Dispose()
        $sha.Dispose()
    }
}

$zipHash = Get-Sha256 $zipPath
$exeHash = Get-Sha256 (Join-Path $stageDir "cineveil.exe")
$dllHash = Get-Sha256 (Join-Path $stageDir "libmpv-2.dll")

$sumsContent = @(
    "$zipHash  $bundleName.zip"
    "$exeHash  $bundleName/cineveil.exe"
    "$dllHash  $bundleName/libmpv-2.dll"
) -join "`r`n"
[System.IO.File]::WriteAllText($sumsPath, "$sumsContent`r`n", (New-Object System.Text.UTF8Encoding($false)))

$zipSizeMb = [math]::Round((Get-Item $zipPath).Length / 1MB, 2)
Write-Host ("Packaged: {0} ({1} MiB)" -f $zipPath, $zipSizeMb)
Write-Host ("SHA-256 : {0}" -f $zipHash)
Write-Host ("Checksums saved -> {0}" -f $sumsPath)

if ($VerifyCleanMedia -ne "") {
    Write-Host "=== Running Clean-Environment Portable Verification ==="
    $cleanRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("cineveil-clean-verify-" + [System.Guid]::NewGuid().ToString("N").Substring(0, 8))
    New-Item -ItemType Directory -Force -Path $cleanRoot | Out-Null
    [System.IO.Compression.ZipFile]::ExtractToDirectory($zipPath, $cleanRoot)

    $extractedDir = Join-Path $cleanRoot $bundleName
    $cleanExe = Join-Path $extractedDir "cineveil.exe"
    $stdoutLog = Join-Path $cleanRoot "stdout.log"
    $stderrLog = Join-Path $cleanRoot "stderr.log"

    $savedEnv = $env:CINEVEIL_LIBMPV_PATH
    Remove-Item Env:\CINEVEIL_LIBMPV_PATH -ErrorAction SilentlyContinue
    try {
        $proc = Start-Process -FilePath $cleanExe `
            -WorkingDirectory $extractedDir `
            -ArgumentList @("--file", (Resolve-Path $VerifyCleanMedia).Path, "--auto-exit", "4") `
            -RedirectStandardOutput $stdoutLog `
            -RedirectStandardError $stderrLog `
            -PassThru
        $null = $proc.Handle
        $proc.WaitForExit()
        $code = $proc.ExitCode
    } finally {
        if ($null -ne $savedEnv) { $env:CINEVEIL_LIBMPV_PATH = $savedEnv }
    }

    $outTxt = if (Test-Path $stdoutLog) { Get-Content -LiteralPath $stdoutLog -Raw -Encoding UTF8 } else { "" }
    Write-Host "Clean launch exit code: $code"
    Write-Host $outTxt.Trim()

    $dataDir = Join-Path $extractedDir "data"
    $hasDb = Test-Path (Join-Path $dataDir "cineveil.db")
    $hasSettings = Test-Path (Join-Path $dataDir "settings.json")
    $hasWv2 = Test-Path (Join-Path $dataDir "webview2")
    $thumbs = @(Get-ChildItem (Join-Path $dataDir "thumbs") -Filter "*.jpg" -ErrorAction SilentlyContinue)
    $strayWv2 = Test-Path (Join-Path $extractedDir "cineveil.exe.WebView2")

    Write-Host ("Clean Portable Checks -> db={0} settings={1} webview2_isolated={2} thumbs={3} stray_wv2_next_to_exe={4}" -f `
        $hasDb, $hasSettings, $hasWv2, $thumbs.Count, $strayWv2)

    if ($code -ne 0 -or -not $hasDb -or -not $hasSettings -or -not $hasWv2 -or $strayWv2) {
        throw "Clean-environment portable launch verification failed!"
    }
    Write-Host "CLEAN_PORTABLE_VERIFY=PASS (isolated folder: $cleanRoot)"
}
