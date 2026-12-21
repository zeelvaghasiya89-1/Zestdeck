# Run with PowerShell 7 on x64 Windows.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^[A-Za-z0-9.-]{3,50}$')][string]$IdentityName,
    [Parameter(Mandatory)][ValidatePattern('^CN=.+')][string]$Publisher,
    [Parameter(Mandatory)][ValidateNotNullOrEmpty()][string]$PublisherDisplayName,
    [string]$MakeAppx,
    [switch]$TestOnly
)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    if (!$MakeAppx) {
        $MakeAppx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" |
            Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
    }
    if (!$MakeAppx -or (Get-AuthenticodeSignature -LiteralPath $MakeAppx).Status -ne 'Valid') {
        throw 'Specify a signed Windows SDK makeappx.exe with -MakeAppx'
    }
    cargo build --release --locked -p zest-gui
    if ($LASTEXITCODE) { throw 'Build failed' }
    $metadata = cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json
    $version = ($metadata.packages | Where-Object name -eq 'zest-gui').version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a numeric release version' }
    $work = Join-Path $env:TEMP ('ZestDeck-MSIX-' + [guid]::NewGuid().ToString('N'))
    $stage = "$work\app"
    [IO.Directory]::CreateDirectory("$stage\Assets") | Out-Null
    Copy-Item -LiteralPath "$($metadata.target_directory)\release\ZestDeck.exe",LICENSE-MIT,LICENSE-APACHE,NOTICE.md,PRIVACY.md,docs\Poppins-OFL.txt -Destination $stage
    foreach ($size in 44,50,150) {
        Copy-Item -LiteralPath "artwork\store\Logo$size.png" -Destination "$stage\Assets"
    }
    & ./Collect-Notices.ps1 -Platform Windows -Output "$stage\licenses"
    $pub = [Security.SecurityElement]::Escape($Publisher)
    $display = [Security.SecurityElement]::Escape($PublisherDisplayName)
    @"
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10" xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10" xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities" IgnorableNamespaces="uap rescap">
  <Identity Name="$IdentityName" Publisher="$pub" Version="$version.0" ProcessorArchitecture="x64"/>
  <Properties><DisplayName>ZestDeck</DisplayName><PublisherDisplayName>$display</PublisherDisplayName><Logo>Assets\Logo50.png</Logo></Properties>
  <Dependencies><TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0"/></Dependencies>
  <Resources><Resource Language="en-us"/></Resources>
  <Applications>
    <Application Id="ZestDeck" Executable="ZestDeck.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="ZestDeck" Description="Share files between nearby devices" BackgroundColor="transparent" Square150x150Logo="Assets\Logo150.png" Square44x44Logo="Assets\Logo44.png"/>
    </Application>
  </Applications>
  <Capabilities>
    <Capability Name="internetClientServer"/>
    <Capability Name="privateNetworkClientServer"/>
    <rescap:Capability Name="runFullTrust"/>
  </Capabilities>
</Package>
"@ | Set-Content -LiteralPath "$stage\AppxManifest.xml" -Encoding utf8
    $file = "$work\ZestDeck-$version-x64.msix"
    & $MakeAppx pack /d $stage /p $file /o
    if ($LASTEXITCODE) { throw 'MSIX packaging failed' }
    & $MakeAppx unpack /p $file /d "$work\unpacked" /o
    if ($LASTEXITCODE -or (Get-FileHash "$work\unpacked\ZestDeck.exe").Hash -ne (Get-FileHash "$stage\ZestDeck.exe").Hash) { throw 'MSIX verification failed' }
    if (!$TestOnly) {
        [IO.Directory]::CreateDirectory("$PSScriptRoot\dist") | Out-Null
        Copy-Item -LiteralPath $file -Destination "$PSScriptRoot\dist" -PassThru | Get-FileHash
    } else { Write-Output "Test only $file" }
} finally { Pop-Location }
