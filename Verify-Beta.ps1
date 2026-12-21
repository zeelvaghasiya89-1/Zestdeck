# PowerShell 7. Validate the actual bytes in the two distribution ZIPs.
[CmdletBinding()]
param(
    [switch]$TestPackages,
    [string]$WindowsThumbprint,
    [string]$AndroidFingerprint
)
$ErrorActionPreference = 'Stop'
$version = ([xml](Get-Content -Raw "$PSScriptRoot/apps/zest-android/AndroidManifest.xml")).manifest.versionName
if (!(Select-String -Path "$PSScriptRoot/Cargo.toml" -SimpleMatch "version = ""$version""")) { throw 'Desktop and Android versions disagree.' }
$win = if ($TestPackages) { 'unsigned' } else { 'signed' }
$android = if ($TestPackages) { 'debug-test-only' } else { 'signed' }
$base = "$PSScriptRoot/dist/ZestDeck-$version"
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { "$env:LOCALAPPDATA/Android/Sdk" }
$tools = "$sdk/build-tools/36.0.0"
if (!$env:JAVA_HOME) { $env:JAVA_HOME = 'C:\Program Files\Android\Android Studio\jbr' }
if (!$TestPackages) {
    $AndroidFingerprint = $AndroidFingerprint -replace '[: ]',''
    if ($WindowsThumbprint -notmatch '^[a-f0-9]{40}$' -or $AndroidFingerprint -notmatch '^[a-f0-9]{64}$') {
        throw 'Provide the expected Windows certificate thumbprint and Android signer SHA-256 fingerprint from your private release records.'
    }
}
$root = Join-Path $env:TEMP ('ZestDeck-verify-' + [guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($root) | Out-Null
function Read-BetaBinary([string]$archive,[string]$entry,[string]$sums) {
    $name = Split-Path $archive -Leaf
    $expected = (Get-FileHash -LiteralPath $archive).Hash
    if ((Get-Content -LiteralPath "$archive.sha256" -Raw).Trim() -ne "$expected  $name") { throw "Archive checksum mismatch for $name" }
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        foreach ($required in $entry,$sums,'LICENSE-MIT','LICENSE-APACHE','NOTICE.md','PRIVACY.md','licenses/inventory.txt') {
            if (@($zip.Entries | Where-Object FullName -eq $required).Count -ne 1) { throw "Missing or duplicate $required in $name" }
        }
        $leaf = Split-Path $entry -Leaf
        $dest = Join-Path $root $leaf
        [IO.Compression.ZipFileExtensions]::ExtractToFile($zip.GetEntry($entry),$dest)
        $reader = [IO.StreamReader]::new($zip.GetEntry($sums).Open())
        try { $line = $reader.ReadToEnd().Trim() } finally { $reader.Dispose() }
        if ($line -ne ((Get-FileHash $dest).Hash + '  ' + $leaf)) { throw "Binary checksum mismatch for $leaf" }
        return $dest
    } finally { $zip.Dispose() }
}
$exe = Read-BetaBinary "$base-Windows-x64-$win.zip" 'dist/v2/ZestDeck.exe' 'dist/v2/SHA256SUMS.txt'
$apk = Read-BetaBinary "$base-Android-$android.zip" 'ZestDeck.apk' 'SHA256SUMS.txt'
$info = & "$tools/aapt2.exe" dump badging $apk
if ($LASTEXITCODE -or !($info -match "^package: name='org.zestdeck.app' .*versionName='$([regex]::Escape($version))'") -or !($info -match "^native-code: .*'arm64-v8a'")) { throw 'Wrong APK package, version or architecture' }
$report = & "$tools/apksigner.bat" verify --print-certs $apk
if ($LASTEXITCODE) { throw 'Invalid Android signature' }
if ($TestPackages) {
    Write-Output 'Local artifacts verified. Test mode does not authorize public distribution.'
    return
}
$sig = Get-AuthenticodeSignature -LiteralPath $exe
if ($sig.Status -ne 'Valid' -or !$sig.TimeStamperCertificate -or $sig.SignerCertificate.Thumbprint -ne $WindowsThumbprint) { throw 'Unexpected, unsigned or untimestamped Windows binary' }
if (!($report -match "^Signer #1 certificate SHA-256 digest: $AndroidFingerprint$") -or ($report -match 'certificate DN: .*Debug|^Signer #2 certificate')) { throw 'Unexpected Android signer' }
Write-Output "Signed ZestDeck $version packages verified. Review the manual release checklist before publishing."
