<#
.SYNOPSIS
  Build the installer of the app: JobTracker-Setup-<version>-<arch>.exe, an ordinary per-user setup program that
  needs no certificate, no administrator rights and no Microsoft Store.

.DESCRIPTION
  Run scripts\build-core.ps1 first, and scripts\fetch-tectonic.ps1 to ship the LaTeX engine with the app.
  Needs Inno Setup 6.3 or later (https://jrsoftware.org/isinfo.php, or `choco install innosetup`).

  Steps: build the unpackaged app (unless -SourceDir names a build), copy it to a staging folder, add the Visual
  C++ runtime DLLs any of its binaries still load (so a clean machine needs nothing else), compile
  installer\JobTracker.iss.

  The setup program is not signed: Windows SmartScreen shows "Windows protected your PC" the first time; "More
  info", then "Run anyway". Sign it with `signtool sign /fd SHA256 /tr <timestamp url> /td SHA256 ...` when you
  have a certificate.

.PARAMETER SourceDir  A finished unpackaged build (the folder with JobTracker.exe); skips the build.
.PARAMETER Version    Default <Version> from Directory.Build.props.
#>
param(
    [ValidateSet('x64', 'arm64')] [string] $Arch = 'x64',
    [string] $Version,
    [string] $OutDir,
    [string] $SourceDir
)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $PSScriptRoot
$project = Join-Path $here 'JobTracker.App\JobTracker.App.csproj'
if (-not $OutDir) { $OutDir = Join-Path $here 'dist' }
New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
if (-not $Version) {
    $Version = ([xml](Get-Content (Join-Path $here 'Directory.Build.props'))).Project.PropertyGroup.Version | Select-Object -First 1
}
$platform = if ($Arch -eq 'arm64') { 'ARM64' } else { 'x64' }

$iscc = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
if (-not $iscc) {
    $iscc = @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $iscc) { throw 'Inno Setup 6 not found (ISCC.exe). Install it: https://jrsoftware.org/isinfo.php or `choco install innosetup`.' }

if (-not $SourceDir) {
    & dotnet build $project -c Release "-p:Platform=$platform" -p:WindowsPackageType=None
    if ($LASTEXITCODE -ne 0) { throw "dotnet build failed ($LASTEXITCODE)" }
    $exe = Get-ChildItem (Join-Path $here "JobTracker.App\bin\$platform\Release") -Recurse -Filter JobTracker.exe |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $exe) { throw 'JobTracker.exe not found in the build output' }
    $SourceDir = $exe.DirectoryName
}
$SourceDir = (Resolve-Path $SourceDir).Path
if (-not (Test-Path (Join-Path $SourceDir 'JobTracker.exe'))) { throw "No JobTracker.exe in $SourceDir" }
if (-not (Test-Path (Join-Path $SourceDir 'jobtracker_ffi.dll'))) { throw "No jobtracker_ffi.dll in $SourceDir (run scripts\build-core.ps1)" }

# Stage a clean copy: no debug symbols, and nothing a later build of the same folder could change under us.
$stage = Join-Path $OutDir "stage-$Arch"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
& robocopy $SourceDir $stage /E /XF *.pdb /NFL /NDL /NJH /NJS /NP | Out-Null
if ($LASTEXITCODE -ge 8) { throw "robocopy failed ($LASTEXITCODE)" }
$global:LASTEXITCODE = 0

# Visual C++ runtime: binaries that still load it get the DLLs next to them (app-local deployment), taken from
# this machine's Visual Studio. Nothing to do when every binary links it statically.
& (Join-Path $PSScriptRoot 'vc-runtime.ps1') -Folder $stage -Arch $Arch -Fix

& $iscc "/DSourceDir=$stage" "/DAppVersion=$Version" "/DArch=$Arch" "/DOutputDir=$OutDir" /Qp (Join-Path $here 'installer\JobTracker.iss')
if ($LASTEXITCODE -ne 0) { throw "ISCC failed ($LASTEXITCODE)" }
$setup = Join-Path $OutDir "JobTracker-Setup-$Version-$Arch.exe"
if (-not (Test-Path $setup)) { throw "Installer not produced: $setup" }
$files = (Get-ChildItem $stage -Recurse -File | Measure-Object Length -Sum)
Write-Host ("Installer: {0} ({1:N0} MB; installs {2:N0} MB in {3} files), not signed" -f $setup, ((Get-Item $setup).Length / 1MB), ($files.Sum / 1MB), $files.Count)
