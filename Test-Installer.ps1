$ErrorActionPreference='Stop'
$test = Join-Path $env:TEMP ('ZestDeck test '+[guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory("$test\dist\v2") | Out-Null
Copy-Item -LiteralPath "$PSScriptRoot\Install-ZestDeck.ps1","$PSScriptRoot\Uninstall-ZestDeck.ps1" -Destination $test
$target = "$test\Install [test]"
$installer = "$test\Install-ZestDeck.ps1"
'stale' | Set-Content "$test\dist\ZestDeck.exe"
foreach ($version in 'first','second','second') {
    $version | Set-Content "$test\dist\v2\ZestDeck.exe"
    $hash = (Get-FileHash "$test\dist\v2\ZestDeck.exe").Hash
    "$hash  ZestDeck.exe" | Set-Content "$test\dist\v2\SHA256SUMS.txt"
    & $installer -PortableDirectory $target
    if ((Get-Content -LiteralPath "$target\ZestDeck.exe") -ne $version) { throw 'Wrong executable' }
}
if ((Get-Content -LiteralPath "$target\ZestDeck.exe.previous") -ne 'first') { throw 'Backup missing' }
'corrupt' | Set-Content "$test\dist\v2\ZestDeck.exe"
try { & $installer -PortableDirectory $target; throw 'Mismatch accepted' } catch { if ($_ -notmatch 'checksum mismatch') { throw } }
if ((Get-Content -LiteralPath "$target\ZestDeck.exe") -ne 'second') { throw 'Failed update changed app' }
'keep' | Set-Content -LiteralPath "$target\other.txt"
& "$test\Uninstall-ZestDeck.ps1" -PortableDirectory $target
if ((Test-Path -LiteralPath "$target\ZestDeck.exe") -or !(Test-Path -LiteralPath "$target\other.txt")) { throw 'Unsafe uninstall' }
Write-Output 'Installer checks passed'
