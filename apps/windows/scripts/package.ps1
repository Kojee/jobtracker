<#
.SYNOPSIS
  Build the signed MSIX package of the app (and, optionally, the .appinstaller file for automatic updates).

.DESCRIPTION
  Run scripts\build-core.ps1 first, and scripts\fetch-tectonic.ps1 to ship the LaTeX engine inside the package.
  Output in -OutDir (default apps\windows\dist):
    JobTracker_<version>_<arch>.msix
    JobTracker.cer            only with -SelfSigned: the certificate a test machine must trust (see README)
    JobTracker.appinstaller   only with -UpdateUrl

  Signing, one of:
    -SelfSigned                           a development certificate, created on first use in the current user's store
    -CertificatePath x.pfx [-CertificatePassword ...]   your code-signing certificate
    -Thumbprint <sha1>                    a certificate already in Cert:\CurrentUser\My (smart card, HSM)
    -Unsigned                             no signature (for a signing service or the Microsoft Store to sign)
  The package's Publisher must equal the certificate's subject: the script writes it into the manifest for the
  build and restores the file afterwards.

.PARAMETER Version    Four-part package version; default <Version> from Directory.Build.props with ".0" appended.
.PARAMETER UpdateUrl  HTTPS folder where the .msix and .appinstaller will be hosted, e.g. https://example.com/jobtracker
#>
param(
    [ValidateSet('x64', 'arm64')] [string] $Arch = 'x64',
    [string] $Version,
    [string] $OutDir,
    [switch] $SelfSigned,
    [string] $CertificatePath,
    [string] $CertificatePassword,
    [string] $Thumbprint,
    [switch] $Unsigned,
    [string] $UpdateUrl
)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $PSScriptRoot
$project = Join-Path $here 'JobTracker.App\JobTracker.App.csproj'
$manifest = Join-Path $here 'JobTracker.App\Package.appxmanifest'
if (-not $OutDir) { $OutDir = Join-Path $here 'dist' }
New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path

if (-not $Version) {
    $props = [xml](Get-Content (Join-Path $here 'Directory.Build.props'))
    $Version = "$($props.Project.PropertyGroup.Version | Select-Object -First 1).0"
}
if ($Version -notmatch '^\d+\.\d+\.\d+\.\d+$') { throw "Version must have four numeric parts, got '$Version'" }

# -- the signing certificate and its subject
$subject = $null
$pfxPassword = $null
if ($SelfSigned) {
    $subject = 'CN=JobTracker Development'
    $cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Subject -eq $subject -and $_.NotAfter -gt (Get-Date).AddDays(7) -and $_.HasPrivateKey } | Select-Object -First 1
    if (-not $cert) {
        $cert = New-SelfSignedCertificate -Type Custom -Subject $subject -KeyUsage DigitalSignature `
            -FriendlyName 'JobTracker Development' -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddYears(3) `
            -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
    }
    $Thumbprint = $cert.Thumbprint
    Export-Certificate -Cert $cert -FilePath (Join-Path $OutDir 'JobTracker.cer') | Out-Null
}
elseif ($CertificatePath) {
    $CertificatePath = (Resolve-Path $CertificatePath).Path
    $flags = [System.Security.Cryptography.X509Certificates.X509KeyStorageFlags]::EphemeralKeySet
    $loaded = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2($CertificatePath, $CertificatePassword, $flags)
    $subject = $loaded.Subject
    $loaded.Dispose()
}
elseif ($Thumbprint) {
    $cert = Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.Thumbprint -eq $Thumbprint } | Select-Object -First 1
    if (-not $cert) { throw "No certificate with thumbprint $Thumbprint in Cert:\CurrentUser\My" }
    $subject = $cert.Subject
}
elseif (-not $Unsigned) {
    throw 'Choose a signing mode: -SelfSigned, -CertificatePath, -Thumbprint or -Unsigned'
}

# -- build the package with the right identity
$original = Get-Content $manifest -Raw
$buildDir = Join-Path $OutDir '_build'
if (Test-Path $buildDir) { Remove-Item $buildDir -Recurse -Force }
try {
    $xml = New-Object System.Xml.XmlDocument
    $xml.PreserveWhitespace = $true
    $xml.LoadXml($original)
    $identity = $xml.Package.Identity
    $identity.SetAttribute('Version', $Version)
    $identity.SetAttribute('ProcessorArchitecture', $Arch)
    if ($subject) { $identity.SetAttribute('Publisher', $subject) }
    $xml.Save($manifest)
    $publisher = $identity.GetAttribute('Publisher')
    $name = $identity.GetAttribute('Name')

    $platform = if ($Arch -eq 'arm64') { 'ARM64' } else { 'x64' }
    & dotnet build $project -c Release "-p:Platform=$platform" "-p:RuntimeIdentifier=win-$Arch" `
        -p:GenerateAppxPackageOnBuild=true -p:AppxBundle=Never -p:UapAppxPackageBuildMode=SideloadOnly `
        -p:AppxPackageSigningEnabled=false "-p:AppxPackageDir=$buildDir\" "-bl:$OutDir\package.binlog"
    if ($LASTEXITCODE -ne 0) { throw "dotnet build (package) failed ($LASTEXITCODE)" }
}
finally {
    [System.IO.File]::WriteAllText($manifest, $original)
}

$built = Get-ChildItem $buildDir -Recurse -Filter *.msix | Select-Object -First 1
if (-not $built) { throw "No .msix was produced under $buildDir" }
$msix = Join-Path $OutDir "JobTracker_${Version}_$Arch.msix"
Copy-Item $built.FullName $msix -Force
Remove-Item $buildDir -Recurse -Force

# -- sign
if (-not $Unsigned) {
    $signtool = Get-ChildItem (Join-Path $env:USERPROFILE '.nuget\packages\microsoft.windows.sdk.buildtools') -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match '\\x64\\' } | Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $signtool) {
        $signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\' } | Sort-Object FullName -Descending | Select-Object -First 1
    }
    if (-not $signtool) { throw 'signtool.exe not found (NuGet package Microsoft.Windows.SDK.BuildTools or the Windows SDK)' }
    $signArgs = @('sign', '/fd', 'SHA256')
    if ($CertificatePath) {
        $signArgs += @('/f', $CertificatePath)
        if ($CertificatePassword) { $signArgs += @('/p', $CertificatePassword) }
        # A timestamp keeps the signature valid after the certificate expires.
        $signArgs += @('/tr', 'http://timestamp.digicert.com', '/td', 'SHA256')
    }
    else {
        $signArgs += @('/sha1', $Thumbprint)
        if (-not $SelfSigned) { $signArgs += @('/tr', 'http://timestamp.digicert.com', '/td', 'SHA256') }
    }
    & $signtool.FullName @signArgs $msix
    if ($LASTEXITCODE -ne 0) { throw "signtool failed ($LASTEXITCODE)" }
}

# -- update feed
if ($UpdateUrl) {
    $base = $UpdateUrl.TrimEnd('/')
    $file = Split-Path $msix -Leaf
    $appInstaller = @"
<?xml version="1.0" encoding="utf-8"?>
<AppInstaller xmlns="http://schemas.microsoft.com/appx/appinstaller/2018" Version="$Version" Uri="$base/JobTracker.appinstaller">
  <MainPackage Name="$name" Publisher="$([System.Security.SecurityElement]::Escape($publisher))" Version="$Version" ProcessorArchitecture="$Arch" Uri="$base/$file" />
  <UpdateSettings>
    <OnLaunch HoursBetweenUpdateChecks="12" ShowPrompt="false" UpdateBlocksActivation="false" />
    <AutomaticBackgroundTask />
  </UpdateSettings>
</AppInstaller>
"@
    [System.IO.File]::WriteAllText((Join-Path $OutDir 'JobTracker.appinstaller'), $appInstaller)
}

Write-Host ("Package: {0} ({1:N0} MB), publisher {2}" -f $msix, ((Get-Item $msix).Length / 1MB), $publisher)
