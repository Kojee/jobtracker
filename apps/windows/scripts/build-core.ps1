<#
.SYNOPSIS
  Build the Rust core for Windows and generate the C# bindings the app compiles against.

.DESCRIPTION
  Output (git-ignored):
    Core\Generated\jobtracker_ffi.cs      UniFFI bindings (namespace JobTrackerCore)
    Core\native\win-<arch>\               jobtracker_ffi.dll and jobtracker.exe (the CLI) for the app
    Core\native\host\                     the same for this machine's architecture, for the tests
  Re-run after any change under core\.

.PARAMETER Arch
  x64 (default) or arm64. arm64 needs `rustup target add aarch64-pc-windows-msvc` and the MSVC ARM64 tools.

.PARAMETER Configuration
  Release (default) or Debug.
#>
param(
    [ValidateSet('x64', 'arm64')] [string] $Arch = 'x64',
    [ValidateSet('Release', 'Debug')] [string] $Configuration = 'Release'
)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $PSScriptRoot
$root = (Resolve-Path (Join-Path $here '..\..')).Path
$triple = if ($Arch -eq 'arm64') { 'aarch64-pc-windows-msvc' } else { 'x86_64-pc-windows-msvc' }
$profileDir = $Configuration.ToLowerInvariant()

Push-Location $root
try {
    $cargoArgs = @('build', '--target', $triple, '-p', 'jobtracker-ffi', '-p', 'jobtracker-cli')
    if ($Configuration -eq 'Release') { $cargoArgs += '--release' }
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }

    $targetRoot = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
    $target = Join-Path $targetRoot "$triple\$profileDir"
    $dll = Join-Path $target 'jobtracker_ffi.dll'
    $cli = Join-Path $target 'jobtracker.exe'

    # uniffi-bindgen-cs tags are vX.Y.Z+v<uniffi-rs version>; the workspace uses uniffi 0.28.3. Upgrade both together.
    $gen = if ($env:UNIFFI_BINDGEN_CS) { $env:UNIFFI_BINDGEN_CS } else { Join-Path $here '.tools\bin\uniffi-bindgen-cs.exe' }
    if (-not (Test-Path $gen)) {
        & cargo install uniffi-bindgen-cs --git https://github.com/NordSecurity/uniffi-bindgen-cs `
            --tag 'v0.9.2+v0.28.3' --root (Join-Path $here '.tools')
        if ($LASTEXITCODE -ne 0) { throw "installing uniffi-bindgen-cs failed ($LASTEXITCODE)" }
    }

    $generated = Join-Path $here 'Core\Generated'
    New-Item -ItemType Directory -Force $generated | Out-Null
    # The generator reads the metadata out of the library, so an arm64 DLL works on an x64 machine too.
    & $gen --library $dll --config (Join-Path $root 'core\crates\ffi\uniffi.toml') --out-dir $generated
    if ($LASTEXITCODE -ne 0) { throw "uniffi-bindgen-cs failed ($LASTEXITCODE)" }

    $hostArch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'arm64' } else { 'x64' }
    $destinations = @("Core\native\win-$Arch")
    if ($Arch -eq $hostArch) { $destinations += 'Core\native\host' }
    foreach ($d in $destinations) {
        $dir = Join-Path $here $d
        New-Item -ItemType Directory -Force $dir | Out-Null
        Copy-Item $dll, $cli -Destination $dir -Force
    }
    Write-Host "Core ($Configuration, $Arch) ready: $(Join-Path $here 'Core')"
}
finally {
    Pop-Location
}
