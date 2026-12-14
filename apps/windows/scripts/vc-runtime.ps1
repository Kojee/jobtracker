<#
.SYNOPSIS
  List the Visual C++ runtime DLLs the native binaries in a folder load, and say which are missing from the
  folder. With -Fix, copy the missing ones from this machine's Visual Studio (app-local deployment). Exits 1
  when some stay missing: on a machine without the Visual C++ redistributable the app would not start.
#>
param(
    [Parameter(Mandatory)] [string] $Folder,
    [ValidateSet('x64', 'arm64')] [string] $Arch = 'x64',
    [switch] $Fix
)
$ErrorActionPreference = 'Stop'
$Folder = (Resolve-Path $Folder).Path
$pattern = [regex] '(?i)\b(vcruntime140(_1)?|msvcp140(_1|_2|_atomic_wait|_codecvt_ids)?|concrt140|vcomp140)\.dll'
$needed = @{}
# Import names are plain ASCII in the file; only the binaries directly in the folder and in tectonic\ are ours to
# satisfy (runtimes\ and similar folders hold copies for other platforms).
$binaries = @(Get-ChildItem $Folder -File | Where-Object { $_.Extension -in '.dll', '.exe' })
$binaries += @(Get-ChildItem (Join-Path $Folder 'tectonic') -File -ErrorAction SilentlyContinue | Where-Object { $_.Extension -in '.dll', '.exe' })
foreach ($file in $binaries) {
    if ($pattern.IsMatch($file.Name)) { continue }
    $text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($file.FullName))
    foreach ($match in $pattern.Matches($text)) {
        $name = $match.Value.ToLowerInvariant()
        if (-not $needed.ContainsKey($name)) { $needed[$name] = @() }
        $relative = $file.FullName.Substring($Folder.Length + 1)
        if ($needed[$name] -notcontains $relative) { $needed[$name] += $relative }
    }
}
if ($needed.Count -eq 0) { Write-Host 'VC runtime: no binary loads it (all linked statically)'; exit 0 }

$redist = $null
$missing = @()
foreach ($name in ($needed.Keys | Sort-Object)) {
    $users = $needed[$name]
    $shown = ($users | Select-Object -First 4) -join ', '
    if ($users.Count -gt 4) { $shown += ", and $($users.Count - 4) more" }
    # A DLL used only from tectonic\ must sit there; otherwise next to JobTracker.exe.
    $targets = @()
    if ($users | Where-Object { $_ -notlike 'tectonic\*' }) { $targets += $Folder }
    if ($users | Where-Object { $_ -like 'tectonic\*' }) { $targets += (Join-Path $Folder 'tectonic') }
    foreach ($target in $targets) {
        if (Test-Path (Join-Path $target $name)) { Write-Host "VC runtime: $name present in $target (loaded by $shown)"; continue }
        if ($Fix) {
            if (-not $redist) {
                $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
                $vs = if (Test-Path $vswhere) { & $vswhere -latest -products * -property installationPath } else { $null }
                if ($vs) {
                    $redist = Get-ChildItem (Join-Path $vs 'VC\Redist\MSVC') -Directory -ErrorAction SilentlyContinue |
                        Where-Object { $_.Name -match '^\d' } | Sort-Object Name -Descending |
                        ForEach-Object { Get-ChildItem (Join-Path $_.FullName $Arch) -Directory -Filter 'Microsoft.VC*.CRT' -ErrorAction SilentlyContinue } |
                        Select-Object -First 1
                }
            }
            $source = if ($redist) { Join-Path $redist.FullName $name } else { $null }
            if ($source -and (Test-Path $source)) {
                Copy-Item $source $target
                Write-Host "VC runtime: $name copied to $target from $($redist.FullName) (loaded by $shown)"
                continue
            }
        }
        Write-Host "VC runtime: $name MISSING in $target (loaded by $shown)"
        $missing += $name
    }
}
if ($missing.Count -gt 0) { Write-Error "Visual C++ runtime DLLs missing: $(($missing | Sort-Object -Unique) -join ', ')"; exit 1 }
exit 0
