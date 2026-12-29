param(
    [switch]$Rebuild
)

$ErrorActionPreference = 'Stop'

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = Split-Path -Parent $ScriptDir
$ExePath = Join-Path $RepoRoot 'target\release\internet-speed-indicator.exe'
$IssPath = Join-Path $ScriptDir 'InternetSpeedIndicator.iss'
$OutputExe = Join-Path $RepoRoot 'dist\InternetSpeedIndicator-Setup-1.0.0.exe'

if ($Rebuild -or -not (Test-Path $ExePath)) {
    Write-Host 'Stopping any running Internet Speed Indicator process...'
    Stop-Process -Name 'internet-speed-indicator' -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 300

    Write-Host 'Building release executable...'
    Push-Location $RepoRoot
    try {
        & cargo +stable-x86_64-pc-windows-gnu build --release --offline
        if ($LASTEXITCODE -ne 0) {
            throw "Release build failed with exit code $LASTEXITCODE"
        }
    } finally {
        Pop-Location
    }
}

$Candidates = @(
    'C:\Program Files (x86)\Inno Setup 6\ISCC.exe',
    'C:\Program Files\Inno Setup 6\ISCC.exe',
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
)

$Iscc = $null
foreach ($Path in $Candidates) {
    if (Test-Path $Path) {
        $Iscc = $Path
        break
    }
}
if (-not $Iscc) {
    $Cmd = Get-Command iscc -ErrorAction SilentlyContinue
    if ($Cmd) {
        $Iscc = $Cmd.Source
    }
}

if (-not $Iscc) {
    throw 'Inno Setup 6 (ISCC.exe) not found. Install it with: winget install --id JRSoftware.InnoSetup'
}

Write-Host "Using Inno Setup compiler: $Iscc"
Write-Host "Compiling installer: $IssPath"

& $Iscc $IssPath
if ($LASTEXITCODE -ne 0) {
    throw "ISCC.exe failed with exit code $LASTEXITCODE"
}

if (-not (Test-Path $OutputExe)) {
    throw "Expected installer output not found: $OutputExe"
}

$SizeMb = [math]::Round((Get-Item $OutputExe).Length / 1MB, 2)
Write-Host "Installer built successfully: $OutputExe ($SizeMb MB)"
