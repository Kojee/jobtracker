<#
.SYNOPSIS
  Stage the LaTeX engine that ships inside the app: a pinned Tectonic build and a pre-filled package cache.

.DESCRIPTION
  Output (git-ignored), picked up by JobTracker.App.csproj and copied next to JobTracker.exe as tectonic\:
    Core\tectonic\win-<arch>\tectonic.exe
    Core\tectonic\win-<arch>\cache.zip      what Tectonic downloaded to compile scripts\tectonic-seed*.tex
                                          (one zip: the cache's URL-encoded file names cannot go into an MSIX)
  At run time the app points the core at this binary (JOBTRACKER_TECTONIC) and unpacks the cache to
  %LOCALAPPDATA%\JobTracker\tectonic-cache on first start (TECTONIC_CACHE_DIR), where Tectonic can add to it.
  Without this step the app still builds; documents then compile only if the user has tectonic.exe on PATH.

  Upgrading: change $Version and $Sha256 together (the digest is on the GitHub release page of the asset).

.PARAMETER Arch       x64 (default). There is no arm64 build of this version; arm64 Windows runs the x64 one.
.PARAMETER NoCache    Skip filling the cache (needs network access to the Tectonic bundle; about 40 MB).
#>
param(
    [ValidateSet('x64', 'arm64')] [string] $Arch = 'x64',
    [switch] $NoCache
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Version = '0.16.9'
$Sha256 = '131a24604785a9600989a3d91225f597df52ac06f00aeffe86fd529f99ee5cdd'
$Asset = "tectonic-$Version-x86_64-pc-windows-msvc.zip"
$Url = "https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%40$Version/$Asset"

$here = Split-Path -Parent $PSScriptRoot
$dest = Join-Path $here "Core\tectonic\win-$Arch"
$exe = Join-Path $dest 'tectonic.exe'
$stamp = Join-Path $dest 'VERSION'
New-Item -ItemType Directory -Force $dest | Out-Null

if (-not ((Test-Path $exe) -and (Test-Path $stamp) -and ((Get-Content $stamp -Raw).Trim() -eq $Version))) {
    $tmp = Join-Path ([System.IO.Path]::GetTempPath()) "jobtracker-tectonic-$([guid]::NewGuid().ToString('N'))"
    New-Item -ItemType Directory -Force $tmp | Out-Null
    try {
        $zip = Join-Path $tmp $Asset
        Invoke-WebRequest -Uri $Url -OutFile $zip
        $actual = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -ne $Sha256) { throw "Checksum mismatch for $Asset`: expected $Sha256, got $actual" }
        Expand-Archive $zip -DestinationPath $tmp -Force
        Copy-Item (Join-Path $tmp 'tectonic.exe') $exe -Force
        Set-Content $stamp $Version
    }
    finally {
        Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
}
Write-Host "Tectonic $Version at $exe"

$cacheZip = Join-Path $dest 'cache.zip'
if (-not $NoCache -and -not (Test-Path $cacheZip)) {
    $work = Join-Path ([System.IO.Path]::GetTempPath()) "jobtracker-tectonic-seed-$([guid]::NewGuid().ToString('N'))"
    $cache = Join-Path $work 'cache'
    $texDir = Join-Path $work 'tex'
    New-Item -ItemType Directory -Force $cache, $texDir | Out-Null
    $env:TECTONIC_CACHE_DIR = $cache
    try {
        foreach ($seed in @(@{ File = 'tectonic-seed.tex'; Required = $true }, @{ File = 'tectonic-seed-icons.tex'; Required = $false })) {
            Copy-Item (Join-Path $PSScriptRoot $seed.File) $texDir -Force
            Push-Location $texDir
            try {
                # The same arguments the core uses (core/crates/docs/src/engine.rs).
                & $exe -X compile $seed.File --untrusted 2>&1 | Where-Object { "$_" -notmatch 'downloading' } | Out-Host
                $code = $LASTEXITCODE
                $ok = ($code -eq 0) -and (Test-Path ([System.IO.Path]::ChangeExtension($seed.File, '.pdf')))
            }
            finally { Pop-Location }
            if (-not $ok -and $seed.Required) { throw "Tectonic could not compile $($seed.File) (exit code $code)" }
            if (-not $ok) { Write-Warning "$($seed.File) did not compile (exit code $code); its packages are not in the cache" }
        }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        [System.IO.Compression.ZipFile]::CreateFromDirectory($cache, $cacheZip)
    }
    finally {
        Remove-Item Env:TECTONIC_CACHE_DIR -ErrorAction SilentlyContinue
        Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
        $global:LASTEXITCODE = 0
    }
}
if (Test-Path $cacheZip) { Write-Host ("Tectonic cache: {0:N0} MB in {1}" -f ((Get-Item $cacheZip).Length / 1MB), $cacheZip) }
# An earlier layout kept the cache as loose files here; they must not be picked up as app content.
$loose = Join-Path $dest 'cache'
if (Test-Path $loose) { Remove-Item $loose -Recurse -Force }
