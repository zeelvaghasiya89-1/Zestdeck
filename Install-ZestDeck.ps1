# Per-user installation. The portable switch also supports isolated upgrade tests.
[CmdletBinding()]
param([string]$PortableDirectory, [switch]$CheckOnly)
$ErrorActionPreference = 'Stop'
$bundle = Join-Path $PSScriptRoot 'dist\v2'
$source = Join-Path $bundle 'ZestDeck.exe'
$manifest = Join-Path $bundle 'SHA256SUMS.txt'
$lines = @(Get-Content -LiteralPath $manifest | Where-Object { $_ -cmatch '^[0-9A-Fa-f]{64}  ZestDeck\.exe$' })
if ($lines.Count -ne 1) { throw 'Expected one ZestDeck.exe checksum in dist\v2\SHA256SUMS.txt.' }
$expected = $lines[0].Substring(0,64)
if ((Get-FileHash -LiteralPath $source).Hash -ne $expected) { throw 'ZestDeck.exe checksum mismatch. Download the complete package again.' }
if ($CheckOnly) { Write-Output "Verified $source"; return }
$dir = if ($PortableDirectory) { [IO.Path]::GetFullPath($PortableDirectory) } else { Join-Path $env:LOCALAPPDATA 'Programs\ZestDeck' }
$exe = Join-Path $dir 'ZestDeck.exe'
if (Get-Process ZestDeck -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }) { throw 'Finish transfers and exit ZestDeck before updating.' }
[IO.Directory]::CreateDirectory($dir) | Out-Null
$stage = Join-Path $dir ("ZestDeck-" + [guid]::NewGuid().ToString('N') + '.tmp')
try {
    [IO.File]::Copy($source,$stage)
    if ((Get-FileHash -LiteralPath $stage).Hash -ne $expected) { throw 'Staged file checksum mismatch.' }
    if (Test-Path -LiteralPath $exe) {
        if ((Get-FileHash -LiteralPath $exe).Hash -ne $expected) {
            [IO.File]::Replace($stage,$exe,"$exe.previous")
        }
    } else { [IO.File]::Move($stage,$exe) }
} finally {
    if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage }
}
if ($PortableDirectory) { Write-Output "Installed portable app at $exe"; return }
$shell = New-Object -ComObject WScript.Shell
foreach ($folder in 'Programs','DesktopDirectory') {
    $link = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath($folder)) 'ZestDeck.lnk'))
    $link.TargetPath = $exe
    $link.IconLocation = "$exe,0"
    $link.WorkingDirectory = $dir
    $link.Description = 'ZestDeck local file sharing'
    $link.Save()
}
# Registry API treats the literal star as the Explorer file class.
$key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Software\Classes\*\shell\ZestDeck')
try {
    $key.SetValue('', 'Send with ZestDeck')
    $key.SetValue('Icon', ('"{0}",0' -f $exe))
    $command = $key.CreateSubKey('command')
    try { $command.SetValue('', ('"{0}" "%1"' -f $exe)) } finally { $command.Dispose() }
} finally { $key.Dispose() }
Write-Output "Installed $exe. Open ZestDeck from Start."
