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
    [string[]] $Only,
    [double] $Delay = 4,
    [int] $TimeoutSeconds = 90
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
$failed = @()

# One image per entry: a page, optionally a sub-state of it (--detail, see each page's code-behind) or the
# editor of a document. The document ids are the demo dataset's (document 10: a tailored CV with four revisions).
# Empty = an empty data folder instead of the demo data, and no page asked for: the app opens on the guide.
# Screen = also capture the real screen while the app is open (what a window render cannot show: WebView2 content).
$shots = @(
    @{ Name = 'positions'; Section = 'positions' }
    @{ Name = 'positions-drawer'; Section = 'positions'; Detail = 'first' }
    @{ Name = 'positions-prepared'; Section = 'positions'; Detail = 'prepared' }
    @{ Name = 'apply'; Section = 'apply' }
    @{ Name = 'apply-answers'; Section = 'apply'; Detail = 'answers' }
    @{ Name = 'applications'; Section = 'applications' }
    @{ Name = 'applications-all'; Section = 'applications'; Detail = 'range-all' }
    @{ Name = 'companies'; Section = 'companies' }
    @{ Name = 'companies-manual'; Section = 'companies'; Detail = 'manual' }
    @{ Name = 'scans'; Section = 'scans' }
    @{ Name = 'scans-error'; Section = 'scans'; Detail = 'error' }
    @{ Name = 'skills'; Section = 'skills' }
    @{ Name = 'profile'; Section = 'profile' }
    @{ Name = 'profile-structured'; Section = 'profile'; Detail = 'structured-profile' }
    @{ Name = 'profile-filters'; Section = 'profile'; Detail = 'scan-filters' }
    @{ Name = 'profile-answers'; Section = 'profile'; Detail = 'saved-answers-edit' }
    @{ Name = 'connect'; Section = 'connect' }
    @{ Name = 'connect-manual'; Section = 'connect'; Detail = 'manual' }
    @{ Name = 'guide'; Section = 'guide' }
    @{ Name = 'guide-commands'; Section = 'guide'; Detail = 'commands' }
    @{ Name = 'guide-first-run'; Section = 'guide'; Detail = 'first-run' }
    @{ Name = 'guide-reference'; Section = 'guide'; Detail = 'reference' }
    @{ Name = 'guide-fresh'; Empty = $true }
    @{ Name = 'settings'; Section = 'settings' }
    @{ Name = 'editor'; Section = 'positions'; Document = 10; Screen = $true; Delay = 12 }
    @{ Name = 'editor-revisions'; Section = 'positions'; Document = 10; Detail = 'revisions'; Screen = $true; Delay = 12 }
    @{ Name = 'editor-diff'; Section = 'positions'; Document = 10; Detail = 'revisions-oldest'; Screen = $true; Delay = 12 }
)
if ($Only) { $shots = $shots | Where-Object { $Only -contains $_.Name } }

function Save-Screen([string] $path) {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $bounds = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bitmap = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose(); $bitmap.Dispose()
}

foreach ($shot in $shots) {
    $name = $shot.Name
    $png = Join-Path $OutDir "$name.png"
    Remove-Item $png -ErrorAction SilentlyContinue
    $wait = if ($shot.Delay) { $shot.Delay } else { $Delay }
    $folder = $DataDir
    if ($shot.Empty) {
        $folder = Join-Path ([System.IO.Path]::GetTempPath()) "jobtracker-empty-$([guid]::NewGuid().ToString('N'))"
        New-Item -ItemType Directory $folder | Out-Null
    }
    # A shot that leaves no picture is tried once more: on the CI runner the editor window's render now and then
    # never completes (editor-diff, since at least 2026-12-18). A shot left on screen falls back to its screen
    # capture after that (below).
    foreach ($try in 1..2) {
        if ($try -gt 1) { Write-Warning "$name`: no snapshot, trying once more" }
        $arguments = @('--data-dir', "`"$folder`"", '--snapshot', "`"$png`"", '--snapshot-delay', $wait, '--no-server')
        if ($shot.Section) { $arguments += @('--section', $shot.Section) }
        if ($shot.Detail) { $arguments += @('--detail', $shot.Detail) }
        if ($shot.Document) { $arguments += @('--document', $shot.Document) }
        if (-not $shot.Screen) { $arguments += '--quit' }
        $process = Start-Process -FilePath $Exe -ArgumentList $arguments -PassThru
        if ($shot.Screen) {
            # Left open: wait for the app's own snapshot, capture the screen, then stop it.
            foreach ($attempt in 1..$TimeoutSeconds) { if ((Test-Path $png) -or $process.HasExited) { break }; Start-Sleep -Seconds 1 }
            Start-Sleep -Seconds 1
            try { Save-Screen (Join-Path $OutDir "$name.screen.png") } catch { Write-Warning "$name`: screen capture failed: $_" }
            if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force; $process.WaitForExit() }
        }
        elseif (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
            Write-Warning "$name`: still running after $TimeoutSeconds s; capturing the screen and stopping it"
            try { Save-Screen (Join-Path $OutDir "$name.hung-screen.png") } catch { }
            Stop-Process -Id $process.Id -Force
            $process.WaitForExit()
        }
        if (Test-Path $png) { break }
    }
    $screen = Join-Path $OutDir "$name.screen.png"
    if (-not (Test-Path $png) -and $shot.Screen -and (Test-Path $screen)) {
        # The app could not render its own picture, but the screen shows the same window.
        Write-Warning "$name`: the app's render did not finish twice; using its screen capture"
        Copy-Item $screen $png
    }
    if (Test-Path $png) { Write-Host "$name`: ok ($((Get-Item $png).Length) bytes)" }
    else { Write-Warning "$name`: NO SNAPSHOT (exit code $($process.ExitCode))"; $failed += $name }
}

# One run left open for a capture of the real screen.
$process = Start-Process -FilePath $Exe -ArgumentList @('--data-dir', "`"$DataDir`"", '--section', 'positions', '--no-server') -PassThru
Start-Sleep -Seconds ([int]$Delay + 4)
try { Save-Screen (Join-Path $OutDir 'screen.png'); Write-Host 'screen: ok' }
catch { Write-Warning "screen capture failed: $_" }
if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force }

$log = Join-Path $env:LOCALAPPDATA 'JobTracker\logs\jobtracker.log'
if (Test-Path $log) { Copy-Item $log (Join-Path $OutDir 'jobtracker.log') -Force }

if ($failed.Count -gt 0) { Write-Error "No snapshot for: $($failed -join ', ')"; exit 1 }
