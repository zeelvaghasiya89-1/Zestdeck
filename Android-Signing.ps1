# PowerShell 7 on Windows. Passwords are entered directly into the JDK console.
[CmdletBinding()]
param([switch]$Create,[switch]$Build)
$ErrorActionPreference='Stop'
$homeDir = Join-Path $env:LOCALAPPDATA 'ZestDeckSigning'
$key = Join-Path $homeDir 'android-release.p12'
$alias = 'zestdeck-release'
$java = if ($env:JAVA_HOME) { $env:JAVA_HOME } else { 'C:\Program Files\Android\Android Studio\jbr' }
$tool = Join-Path $java 'bin\keytool.exe'
if (!(Test-Path -LiteralPath $tool)) { throw 'Set JAVA_HOME to a JDK installation.' }
if ($Create -and $Build) { throw 'Back up the new key before running -Build separately.' }
if ($Create) {
    if (Test-Path -LiteralPath $key) { throw 'The release key already exists. Refusing to overwrite it.' }
    if (Test-Path -LiteralPath $homeDir) { throw 'Review the existing signing directory before creating any key.' }
    $owner = [Security.Principal.WindowsIdentity]::GetCurrent().User
    $acl = [Security.AccessControl.DirectorySecurity]::new()
    $acl.SetOwner($owner)
    $acl.SetAccessRuleProtection($true,$false)
    $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($owner,'FullControl','ContainerInherit,ObjectInherit','None','Allow'))
    [IO.FileSystemAclExtensions]::Create([IO.DirectoryInfo]::new($homeDir),$acl)
    Write-Host 'Choose a unique password and save it in your password manager. Input stays hidden.'
    & $tool -genkeypair -keystore $key -storetype PKCS12 -alias $alias -keyalg RSA -keysize 3072 -validity 10950 -dname 'CN=ZestDeck Android Release'
    if ($LASTEXITCODE -or !(Test-Path -LiteralPath $key)) { throw 'Key generation failed. Inspect the signing directory before retrying.' }
    Write-Host "Back up $key to private offline storage. Keep the password separately."
    Write-Host 'Record the SHA-256 fingerprint printed below.'
    & $tool -list -v -keystore $key -alias $alias
    if ($LASTEXITCODE) { throw 'Could not verify the new key.' }
} elseif ($Build) {
    if (!(Test-Path -LiteralPath $key -PathType Leaf)) { throw 'No release key found. Restore your backup or run -Create for a new app.' }
    if ($env:ZEST_STORE_PASS -or $env:ZEST_KEY_PASS) { throw 'Use a clean PowerShell session without CI signing variables.' }
    $priorKey = $env:ZEST_KEYSTORE
    $priorAlias = $env:ZEST_ALIAS
    try {
        $env:ZEST_KEYSTORE=$key
        $env:ZEST_ALIAS=$alias
        & "$PSScriptRoot/Package-Android.ps1" -Release -InteractiveSigning
    } finally {
        $env:ZEST_KEYSTORE=$priorKey
        $env:ZEST_ALIAS=$priorAlias
    }
} else {
    Write-Host "Signing key exists: $(Test-Path -LiteralPath $key -PathType Leaf)"
    Write-Host 'Use -Create once, then -Build after you back up the key.'
}
