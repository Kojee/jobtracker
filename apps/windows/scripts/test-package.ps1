<#
.SYNOPSIS
  Install the MSIX package, start the installed app, and check what only a packaged run can show. For CI or a
  test machine (needs an elevated prompt to trust a self-signed certificate).

.DESCRIPTION
  Checks, in order:
    1. the package installs (after trusting -Certificate, when given);
    2. the installed app starts through its `jobtracker-app.exe` alias, opens a data folder under %LOCALAPPDATA%
       and writes a snapshot PNG;
    3. the data folder is at the real path (visible to this, unpackaged, process): the agent and other tools
       must see the same files as the app;
    4. the local server answers on http://127.0.0.1:<port>/health while the app runs;
    5. the bundled Tectonic was found (when the package has one);
    6. uninstalling leaves the data folder in place.
  The test data folder is %LOCALAPPDATA%\JobTracker-PackageTest (deleted at the end); your own data is not opened.
#>
param(
    [Parameter(Mandatory)] [string] $Msix,
    [string] $Certificate,
    [string] $OutDir = '.',
    [string] $PackageName = 'MarcoFilippozzi.JobTracker',
    [switch] $KeepInstalled
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
$dataDir = Join-Path $env:LOCALAPPDATA 'JobTracker-PackageTest'
$png = Join-Path $OutDir 'packaged.png'
$failures = @()
function Check([string] $what, [bool] $ok, [string] $detail = '') {
    if ($ok) { Write-Host "PASS  $what $detail" } else { Write-Host "FAIL  $what $detail"; $script:failures += $what }
}

if ($Certificate) {
    Import-Certificate -FilePath $Certificate -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
}
Get-AppxPackage -Name $PackageName | Remove-AppxPackage
if (Test-Path $dataDir) { Remove-Item $dataDir -Recurse -Force }
Remove-Item $png -ErrorAction SilentlyContinue

Add-AppxPackage -Path $Msix
$package = Get-AppxPackage -Name $PackageName
Check 'package installs' ($null -ne $package) "($($package.PackageFullName))"
if (-not $package) { exit 1 }

try {
    $alias = Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\jobtracker-app.exe'
    Check 'execution alias exists' (Test-Path $alias) $alias
    $arguments = @('--data-dir', "`"$dataDir`"", '--section', 'connect', '--snapshot', "`"$png`"", '--snapshot-delay', '12', '--quit')
    if (Test-Path $alias) { Start-Process -FilePath $alias -ArgumentList $arguments }
    else { Start-Process -FilePath "shell:AppsFolder\$($package.PackageFamilyName)!App" -ArgumentList $arguments }

    # While the app is up (the snapshot delay), the server must answer.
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

    $db = Join-Path $dataDir 'jobtracker.sqlite3'
    Check 'data folder is at the real %LOCALAPPDATA% path' (Test-Path $db) $db
    $redirected = Join-Path $env:LOCALAPPDATA "Packages\$($package.PackageFamilyName)\LocalCache\Local\JobTracker-PackageTest"
    Check 'nothing was redirected into the package folder' (-not (Test-Path $redirected)) $redirected

    $log = Join-Path $env:LOCALAPPDATA 'JobTracker\logs\jobtracker.log'
    if (Test-Path $log) {
        Copy-Item $log (Join-Path $OutDir 'packaged.log') -Force
        $text = Get-Content $log -Raw
        Check 'app reports it runs packaged' ($text -match 'packaged: True')
        if (Test-Path (Join-Path $package.InstallLocation 'tectonic\tectonic.exe')) {
            Check 'bundled Tectonic is used' ($text -match 'tectonic: ')
            Check 'Tectonic cache was copied out of the package' (Test-Path (Join-Path $env:LOCALAPPDATA 'JobTracker\tectonic-cache'))
        }
        else { Write-Host 'SKIP  Tectonic checks (not in this package)' }
        Check 'plugin copy exists' (Test-Path (Join-Path $env:LOCALAPPDATA 'JobTracker\plugin\.claude-plugin'))
        Check 'extension copy exists' (Test-Path (Join-Path $env:LOCALAPPDATA 'JobTracker\extension\manifest.json'))
    }
    else { Check 'app log exists' $false $log }
}
finally {
    if (-not $KeepInstalled) {
        Get-AppxPackage -Name $PackageName | Remove-AppxPackage
        Check 'data survives uninstall' (Test-Path (Join-Path $dataDir 'jobtracker.sqlite3'))
        Remove-Item $dataDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($failures.Count -gt 0) { Write-Error "Package test failed: $($failures -join '; ')"; exit 1 }
Write-Host 'Package test passed'
