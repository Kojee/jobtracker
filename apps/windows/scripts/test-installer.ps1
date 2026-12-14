<#
.SYNOPSIS
  Run the setup program silently, start the installed app, check it, and uninstall. For CI or a test machine.

.DESCRIPTION
  Checks, in order:
    1. setup finishes and puts JobTracker.exe in %LOCALAPPDATA%\Programs\JobTracker, with a Start menu shortcut
       and an entry in "Installed apps";
    2. every Visual C++ runtime DLL the installed binaries load is in the folder (a clean machine has none);
    3. the installed app starts, opens a data folder, serves /health and writes a snapshot PNG;
    4. it uses the Tectonic that was installed with it, and that Tectonic runs;
    5. uninstalling removes the program and leaves the data folder in place.
  The test data folder is %LOCALAPPDATA%\JobTracker-InstallerTest (deleted at the end); your own data is not opened.
#>
param(
    [Parameter(Mandatory)] [string] $Setup,
    [string] $OutDir = '.',
    [switch] $KeepInstalled
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
$Setup = (Resolve-Path $Setup).Path
$installDir = Join-Path $env:LOCALAPPDATA 'Programs\JobTracker'
$exe = Join-Path $installDir 'JobTracker.exe'
$dataDir = Join-Path $env:LOCALAPPDATA 'JobTracker-InstallerTest'
$png = Join-Path $OutDir 'installed.png'
$failures = @()
function Check([string] $what, [bool] $ok, [string] $detail = '') {
    if ($ok) { Write-Host "PASS  $what $detail" } else { Write-Host "FAIL  $what $detail"; $script:failures += $what }
}

Get-Process -Name JobTracker -ErrorAction SilentlyContinue | Stop-Process -Force
if (Test-Path $dataDir) { Remove-Item $dataDir -Recurse -Force }
Remove-Item $png -ErrorAction SilentlyContinue

$setupLog = Join-Path $OutDir 'setup.log'
$run = Start-Process -FilePath $Setup -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', "/LOG=`"$setupLog`"" -Wait -PassThru
Check 'setup finishes' ($run.ExitCode -eq 0) "(exit code $($run.ExitCode))"
Check 'program is installed' (Test-Path $exe) $exe
if (-not (Test-Path $exe)) { exit 1 }

try {
    $shortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\JobTracker.lnk'
    Check 'Start menu shortcut exists' (Test-Path $shortcut) $shortcut
    $entry = Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall' -ErrorAction SilentlyContinue |
        Where-Object { $_.GetValue('DisplayName') -eq 'JobTracker' } | Select-Object -First 1
    Check 'listed in Installed apps' ($null -ne $entry) $(if ($entry) { "(version $($entry.GetValue('DisplayVersion')))" })

    $runtimeOk = $true
    try { & (Join-Path $PSScriptRoot 'vc-runtime.ps1') -Folder $installDir } catch { $runtimeOk = $false; Write-Host $_ }
    Check 'needs no Visual C++ redistributable' $runtimeOk

    $arguments = @('--data-dir', "`"$dataDir`"", '--section', 'connect', '--snapshot', "`"$png`"", '--snapshot-delay', '12', '--quit')
    Start-Process -FilePath $exe -ArgumentList $arguments

    $health = $null
    foreach ($attempt in 1..20) {
        Start-Sleep -Milliseconds 500
        try { $health = Invoke-RestMethod -Uri 'http://127.0.0.1:47831/health' -TimeoutSec 2; break } catch { }
    }
    Check 'local server answers /health' ($null -ne $health) ($health | ConvertTo-Json -Compress)

    foreach ($attempt in 1..90) { if (Test-Path $png) { break }; Start-Sleep -Seconds 1 }
    Check 'installed app wrote a snapshot' (Test-Path $png)
    foreach ($attempt in 1..30) { if (-not (Get-Process -Name JobTracker -ErrorAction SilentlyContinue)) { break }; Start-Sleep -Seconds 1 }
    Get-Process -Name JobTracker -ErrorAction SilentlyContinue | Stop-Process -Force

    Check 'data folder was created' (Test-Path (Join-Path $dataDir 'jobtracker.sqlite3')) $dataDir

    $tectonic = Join-Path $installDir 'tectonic\tectonic.exe'
    if (Test-Path $tectonic) {
        $log = Join-Path $env:LOCALAPPDATA 'JobTracker\logs\jobtracker.log'
        $text = if (Test-Path $log) { Get-Content $log -Raw } else { '' }
        Check 'installed Tectonic is used' ($text.IndexOf("tectonic: $tectonic", [StringComparison]::OrdinalIgnoreCase) -ge 0) $tectonic
        $version = & $tectonic --version
        Check 'installed Tectonic runs' ($LASTEXITCODE -eq 0) "($version)"
        Check 'Tectonic cache was unpacked' (Test-Path (Join-Path $env:LOCALAPPDATA 'JobTracker\tectonic-cache'))
    }
    else { Write-Host 'SKIP  Tectonic checks (not in this installer)' }
    Check 'plugin copy exists' (Test-Path (Join-Path $env:LOCALAPPDATA 'JobTracker\plugin\.claude-plugin'))
    Check 'extension copy exists' (Test-Path (Join-Path $env:LOCALAPPDATA 'JobTracker\extension\manifest.json'))
}
finally {
    if (-not $KeepInstalled) {
        $uninstaller = Get-ChildItem $installDir -Filter 'unins*.exe' | Select-Object -First 1
        if ($uninstaller) {
            Start-Process -FilePath $uninstaller.FullName -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait
            # The uninstaller continues from a temporary copy after the first process returns.
            foreach ($attempt in 1..60) { if (-not (Test-Path $exe)) { break }; Start-Sleep -Seconds 1 }
        }
        Check 'uninstall removes the program' (-not (Test-Path $exe)) $installDir
        Check 'data survives uninstall' (Test-Path (Join-Path $dataDir 'jobtracker.sqlite3'))
        Remove-Item $dataDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
$global:LASTEXITCODE = 0
if ($failures.Count -gt 0) { Write-Error "Installer test failed: $($failures -join '; ')"; exit 1 }
Write-Host 'Installer test passed'
