[CmdletBinding()]
param([string]$PortableDirectory)
$ErrorActionPreference = 'Stop'
$dir = if ($PortableDirectory) { [IO.Path]::GetFullPath($PortableDirectory) } else { Join-Path $env:LOCALAPPDATA 'Programs\ZestDeck' }
$exe = Join-Path $dir 'ZestDeck.exe'
if (Get-Process ZestDeck -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }) { throw 'Finish transfers and exit ZestDeck before uninstalling.' }
if (!$PortableDirectory) {
    $shell = New-Object -ComObject WScript.Shell
    foreach ($folder in 'Programs','DesktopDirectory') {
        $path = Join-Path ([Environment]::GetFolderPath($folder)) 'ZestDeck.lnk'
        if ((Test-Path -LiteralPath $path) -and $shell.CreateShortcut($path).TargetPath -eq $exe) { Remove-Item -LiteralPath $path }
    }
    $base = 'Software\Classes\*\shell\ZestDeck'
    $user = [Microsoft.Win32.Registry]::CurrentUser
    $key = $user.OpenSubKey("$base\command")
    if ($key) {
        try { $owned = $key.GetValue('') -eq ('"{0}" "%1"' -f $exe) } finally { $key.Dispose() }
        if ($owned) { $user.DeleteSubKeyTree($base,$false) }
    }
}
if (Test-Path -LiteralPath $exe -PathType Leaf) { Remove-Item -LiteralPath $exe }
Write-Output 'Removed ZestDeck GUI. Downloads, settings, backups and any separately installed CLI are preserved.'
