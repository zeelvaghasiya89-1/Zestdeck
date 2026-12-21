# PowerShell 7. Produce a clearly labeled archive with the APK and license notices.
param([switch]$Release,[switch]$Emulator,[switch]$UseBuiltLibrary,[switch]$InteractiveSigning)
$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
    & ./apps/zest-android/build-apk.ps1 -Release:$Release -InteractiveSigning:$InteractiveSigning -Emulator:$Emulator -UseBuiltLibrary:$UseBuiltLibrary
    $channel = if ($Release) { 'signed' } else { 'debug-test-only' }
    $folder = if ($Release) { 'dist/signed' } else { 'dist/v2' }
    $apk = Join-Path $folder 'ZestDeck.apk'
    $version = ([xml](Get-Content -Raw apps/zest-android/AndroidManifest.xml)).manifest.versionName
    $stage = Join-Path $env:TEMP ('ZestDeck-android-' + [guid]::NewGuid().ToString('N'))
    [IO.Directory]::CreateDirectory("$stage\docs") | Out-Null
    Copy-Item -LiteralPath $apk,LICENSE-MIT,LICENSE-APACHE,NOTICE.md,PRIVACY.md,CHANGELOG.md -Destination $stage
    Copy-Item -LiteralPath docs\Poppins-OFL.txt -Destination "$stage\docs"
    & ./Collect-Notices.ps1 -Platform Android -Output "$stage\licenses"
    ((Get-FileHash $apk).Hash + '  ZestDeck.apk') | Set-Content "$stage\SHA256SUMS.txt" -Encoding ascii
    $path = Join-Path $PSScriptRoot "dist\ZestDeck-$version-Android-$channel.zip"
    [IO.Compression.ZipFile]::CreateFromDirectory($stage,"$stage.zip")
    Copy-Item -LiteralPath "$stage.zip" -Destination $path -Force
    ((Get-FileHash $path).Hash + '  ' + (Split-Path $path -Leaf)) | Set-Content "$path.sha256" -Encoding ascii
    Write-Output $path
} finally { Pop-Location }
