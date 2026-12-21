# Run with PowerShell 7 from a Windows source checkout.
[CmdletBinding()]
param([string]$CertificateThumbprint,[string]$TimestampServer)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    cargo build --release --locked -p zest-gui
    if ($LASTEXITCODE) { throw 'GUI build failed' }
    $version = (cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json).packages |
        Where-Object name -eq 'zest-gui' | Select-Object -ExpandProperty version
    if (!$version) { throw 'No GUI version found' }
    $dir = Join-Path $PSScriptRoot 'dist\v2'
    [IO.Directory]::CreateDirectory($dir) | Out-Null
    $exe = Join-Path $dir 'ZestDeck.exe'
    Copy-Item -LiteralPath 'target\release\ZestDeck.exe' -Destination $exe -Force
    $channel = 'unsigned'
    if ($CertificateThumbprint) {
        if ($CertificateThumbprint -notmatch '^[a-fA-F0-9]{40}$' -or !$TimestampServer) { throw 'Use a certificate thumbprint and timestamp server.' }
        $cert = Get-Item -LiteralPath "Cert:\CurrentUser\My\$CertificateThumbprint"
        $sig = Set-AuthenticodeSignature -FilePath $exe -Certificate $cert -HashAlgorithm SHA256 -TimestampServer $TimestampServer
        if ($sig.Status -ne 'Valid' -or !$sig.TimeStamperCertificate) { throw 'Windows signing or timestamp failed' }
        $channel = 'signed'
    }
    $sum = (Get-FileHash -LiteralPath $exe).Hash + '  ZestDeck.exe'
    $sum | Set-Content "$dir\SHA256SUMS.txt" -Encoding ascii
    foreach ($name in 'ZestDeck.apk','ZestDeck.apk.idsig') {
        if (Test-Path -LiteralPath "$dir\$name") {
            ((Get-FileHash -LiteralPath "$dir\$name").Hash + "  $name") | Add-Content "$dir\SHA256SUMS.txt" -Encoding ascii
        }
    }
    $stage = Join-Path $env:TEMP ('ZestDeck-beta-' + [guid]::NewGuid().ToString('N'))
    [IO.Directory]::CreateDirectory("$stage\dist\v2") | Out-Null
    [IO.Directory]::CreateDirectory("$stage\docs") | Out-Null
    Copy-Item -LiteralPath $exe -Destination "$stage\dist\v2"
    $sum | Set-Content "$stage\dist\v2\SHA256SUMS.txt" -Encoding ascii
    Copy-Item -LiteralPath Install-ZestDeck.ps1,Uninstall-ZestDeck.ps1,LICENSE-MIT,LICENSE-APACHE,NOTICE.md,PRIVACY.md,CHANGELOG.md,START-HERE.txt -Destination $stage
    Copy-Item -LiteralPath docs\Poppins-OFL.txt -Destination "$stage\docs"
    & ./Collect-Notices.ps1 -Platform Windows -Output "$stage\licenses"
    & "$stage\Install-ZestDeck.ps1" -CheckOnly
    $path = Join-Path $PSScriptRoot "dist\ZestDeck-$version-Windows-x64-$channel.zip"
    $tmp = "$stage.zip"
    [IO.Compression.ZipFile]::CreateFromDirectory($stage,$tmp)
    Copy-Item -LiteralPath $tmp -Destination $path -Force
    ((Get-FileHash $path).Hash + '  ' + (Split-Path $path -Leaf)) | Set-Content "$path.sha256" -Encoding ascii
    Write-Output $path
} finally { Pop-Location }
