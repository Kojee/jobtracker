<#
.SYNOPSIS
  Start the built app once per page against a data folder and save a PNG of each (CI and manual checks).

.DESCRIPTION
  Uses the app's own snapshot option (see LaunchOptions): the app renders its window into the file and quits.
  One extra run takes a capture of the whole screen, which also shows what an in-app render cannot
  (title bar buttons, backdrop, WebView2 content, dialogs).
  Exit code 1 when a page produced no image.

.PARAMETER Exe       Path to JobTracker.exe (an unpackaged build).
.PARAMETER DataDir   The data folder to show. Use demo data (`jobtracker seed-demo`), never your own.
.PARAMETER OutDir    Where the PNG files and the app log go.
#>
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $DataDir,
    [Parameter(Mandatory)] [string] $OutDir,
    [string[]] $Sections = @('positions', 'apply', 'applications', 'companies', 'scans', 'skills', 'profile', 'connect', 'settings'),
    [double] $Delay = 4,
    [int] $TimeoutSeconds = 90
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
$failed = @()

function Save-Screen([string] $path) {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $bounds = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bitmap = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose(); $bitmap.Dispose()
}

foreach ($section in $Sections) {
    $png = Join-Path $OutDir "$section.png"
    Remove-Item $png -ErrorAction SilentlyContinue
    $arguments = @('--data-dir', "`"$DataDir`"", '--section', $section, '--snapshot', "`"$png`"",
        '--snapshot-delay', $Delay, '--quit', '--no-server')
    $process = Start-Process -FilePath $Exe -ArgumentList $arguments -PassThru
    if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
        Write-Warning "$section`: still running after $TimeoutSeconds s; capturing the screen and stopping it"
        Save-Screen (Join-Path $OutDir "$section.hung-screen.png")
        Stop-Process -Id $process.Id -Force
        $process.WaitForExit()
    }
    if (Test-Path $png) { Write-Host "$section`: ok ($((Get-Item $png).Length) bytes)" }
    else { Write-Warning "$section`: NO SNAPSHOT (exit code $($process.ExitCode))"; $failed += $section }
}

# One run left open for a capture of the real screen.
$process = Start-Process -FilePath $Exe -ArgumentList @('--data-dir', "`"$DataDir`"", '--section', $Sections[0], '--no-server') -PassThru
Start-Sleep -Seconds ([int]$Delay + 4)
try { Save-Screen (Join-Path $OutDir 'screen.png'); Write-Host 'screen: ok' }
catch { Write-Warning "screen capture failed: $_" }
if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force }

$log = Join-Path $env:LOCALAPPDATA 'JobTracker\logs\jobtracker.log'
if (Test-Path $log) { Copy-Item $log (Join-Path $OutDir 'jobtracker.log') -Force }

if ($failed.Count -gt 0) { Write-Error "No snapshot for: $($failed -join ', ')"; exit 1 }
