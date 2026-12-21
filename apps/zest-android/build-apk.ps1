param([switch]$UseBuiltLibrary,[switch]$Emulator,[switch]$Release,[switch]$InteractiveSigning)
$ErrorActionPreference = "Stop"

if ($Release) {
    if ($Emulator -or $UseBuiltLibrary) { throw "Release requires a fresh ARM64 build." }
    $required = @('ZEST_KEYSTORE','ZEST_ALIAS')
    if (!$InteractiveSigning) { $required += @('ZEST_STORE_PASS','ZEST_KEY_PASS') }
    foreach ($name in $required) {
        if (![Environment]::GetEnvironmentVariable($name)) { throw "Missing private signing setting $name" }
    }
    if (!(Test-Path -LiteralPath $env:ZEST_KEYSTORE -PathType Leaf) -or $env:ZEST_ALIAS -eq 'androiddebugkey') { throw "A release keystore and release alias are required" }
}
$SdkRoot = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { "$env:LOCALAPPDATA\Android\Sdk" }
$BuildTools = "$SdkRoot\build-tools\36.0.0"
$AndroidJar = "$SdkRoot\platforms\android-37.0\android.jar"
$JbrBin = if ($env:JAVA_HOME) { Join-Path $env:JAVA_HOME "bin" } else { "C:\Program Files\Android\Android Studio\jbr\bin" }

$Aapt2 = "$BuildTools\aapt2.exe"
$D8 = "$BuildTools\d8.bat"
$ZipAlign = "$BuildTools\zipalign.exe"
$ApkSigner = "$BuildTools\apksigner.bat"
$Javac = "$JbrBin\javac.exe"
$Keytool = "$JbrBin\keytool.exe"

$env:JAVA_HOME = Split-Path -Parent $JbrBin
$env:PATH = "$JbrBin;$env:PATH"

$ProjectDir = Split-Path -Parent $MyInvocation.MyCommand.Path
if (!$UseBuiltLibrary) {
    $ndk = $env:ANDROID_NDK_HOME
    if (!$ndk) { $ndk = (Get-ChildItem "$SdkRoot/ndk" -Directory | Sort-Object Name -Descending | Select-Object -First 1).FullName }
    $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = Join-Path $ndk "toolchains/llvm/prebuilt/windows-x86_64/bin/aarch64-linux-android26-clang.cmd"
    if (!(Test-Path $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER)) { throw "Install Android NDK and set ANDROID_NDK_HOME" }
    $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="--cfg aes_armv8 --cfg polyval_armv8 -C link-arg=-Wl,-z,max-page-size=16384"
    & cargo build --locked --release --manifest-path "$ProjectDir/../../Cargo.toml" --target aarch64-linux-android --lib -p zest-direct
    if ($LASTEXITCODE) { throw "Rust library build failed" }
    if ($Emulator) {
        $env:CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER = Join-Path $ndk "toolchains/llvm/prebuilt/windows-x86_64/bin/x86_64-linux-android26-clang.cmd"
        & cargo build --locked --release --manifest-path "$ProjectDir/../../Cargo.toml" --target x86_64-linux-android --lib -p zest-direct
        if ($LASTEXITCODE) { throw "Emulator library build failed" }
    }
}
$BuildDir = Join-Path $ProjectDir ("build/run-" + [Guid]::NewGuid().ToString("N"))
$DistDir = Join-Path $ProjectDir "../../dist/v2"
if ($Release) { $DistDir = Join-Path $ProjectDir "../../dist/signed" }
$OutApk = "$DistDir\ZestDeck.apk"
$Keystore = Join-Path $ProjectDir "build/debug.keystore"

New-Item -ItemType Directory -Force -Path "$BuildDir\res", "$BuildDir\gen", "$BuildDir\classes", "$BuildDir\dex", $DistDir | Out-Null

Write-Host "[1/6] Compiling resources with aapt2..."
& $Aapt2 compile --dir "$ProjectDir\res" -o "$BuildDir\res\compiled.zip"
if ($LASTEXITCODE -ne 0) { throw "aapt2 compile failed" }

Write-Host "[2/6] Linking resources and generating R.java..."
& $Aapt2 link `
    -I $AndroidJar `
    --manifest "$ProjectDir\AndroidManifest.xml" `
    --java "$BuildDir\gen" `
    -o "$BuildDir\unsigned.apk" `
    "$BuildDir\res\compiled.zip"
if ($LASTEXITCODE -ne 0) { throw "aapt2 link failed" }

Write-Host "[3/6] Compiling Java sources with javac..."
$JavaFiles = Get-ChildItem -Recurse -Filter "*.java" -Path "$ProjectDir\src", "$BuildDir\gen" | Select-Object -ExpandProperty FullName
$Core = Join-Path $ProjectDir "build/zxing-core-3.5.3.jar"
if (!(Test-Path $Core)) { Invoke-WebRequest -Uri "https://repo.maven.apache.org/maven2/com/google/zxing/core/3.5.3/core-3.5.3.jar" -OutFile $Core }
if((Get-FileHash $Core).Hash -ne "8D8064C1636FDAEF7189DD9055C7D59950A8940A12F2293956446EC3C109FD82"){throw "Unexpected ZXing checksum"}
& $Javac --release 11 -classpath "$AndroidJar;$Core" -d "$BuildDir\classes" $JavaFiles
if ($LASTEXITCODE -ne 0) { throw "javac failed" }

Write-Host "[4/6] Converting bytecode to DEX with d8..."
$ClassFiles = Get-ChildItem -Recurse -Filter "*.class" -Path "$BuildDir\classes" | Select-Object -ExpandProperty FullName
& $D8 --lib $AndroidJar --min-api 26 --output "$BuildDir\dex" $ClassFiles $Core
if ($LASTEXITCODE -ne 0) { throw "d8 failed" }

Write-Host "[5/6] Packaging classes.dex and aligning APK..."
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::Open("$BuildDir\unsigned.apk", [System.IO.Compression.ZipArchiveMode]::Update)
[System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, "$BuildDir\dex\classes.dex", "classes.dex") | Out-Null
$Library = Join-Path $ProjectDir "../../target/aarch64-linux-android/release/libzest_direct.so"
[System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $Library, "lib/arm64-v8a/libzest_direct.so") | Out-Null
if($Emulator){
    $EmuLibrary = Join-Path $ProjectDir "../../target/x86_64-linux-android/release/libzest_direct.so"
    [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,$EmuLibrary,"lib/x86_64/libzest_direct.so") | Out-Null
}
$zip.Dispose()

& $ZipAlign -f 4 "$BuildDir\unsigned.apk" "$BuildDir\aligned.apk"
if ($LASTEXITCODE -ne 0) { throw "zipalign failed" }

if ($Release) {
    $privateArgs = @()
    if (!$InteractiveSigning) { $privateArgs = @('--ks-pass','env:ZEST_STORE_PASS','--key-pass','env:ZEST_KEY_PASS') }
    & $ApkSigner sign --ks $env:ZEST_KEYSTORE --ks-key-alias $env:ZEST_ALIAS @privateArgs --out $OutApk "$BuildDir/aligned.apk"
    if ($LASTEXITCODE) { throw "Release signing failed" }
} else {
Write-Host "[6/6] Signing APK with debug keystore..."
if (!(Test-Path -LiteralPath $Keystore)) {
& $Keytool -genkeypair -v `
    -keystore $Keystore `
    -alias androiddebugkey `
    -keyalg RSA -keysize 2048 -validity 10000 `
    -storepass android -keypass android `
    -dname "CN=ZestDeck Debug,O=ZestDeck,C=US" | Out-Null
if ($LASTEXITCODE -ne 0) { throw "keytool failed" }
}

& $ApkSigner sign `
    --ks $Keystore `
    --ks-key-alias androiddebugkey `
    --ks-pass pass:android `
    --key-pass pass:android `
    --out $OutApk `
    "$BuildDir\aligned.apk"
if ($LASTEXITCODE -ne 0) { throw "apksigner failed" }

}
& $ApkSigner verify --verbose $OutApk
if ($LASTEXITCODE) { throw "APK verification failed" }
if (!$Release) { Write-Warning "Local debug signing only. Do not publish this APK." }
$sums = @()
if (Test-Path -LiteralPath "$DistDir/SHA256SUMS.txt") {
    $sums = @(Get-Content -LiteralPath "$DistDir/SHA256SUMS.txt" | Where-Object { $_ -cmatch '^[A-Fa-f0-9]{64}  ZestDeck\.exe$' })
}
foreach ($file in 'ZestDeck.apk','ZestDeck.apk.idsig') {
    if (Test-Path -LiteralPath "$DistDir/$file") { $sums += ((Get-FileHash -LiteralPath "$DistDir/$file").Hash + "  $file") }
}
$sums | Set-Content "$DistDir/SHA256SUMS.txt" -Encoding ascii
Write-Host "SUCCESS: Built signed APK at $OutApk"
Get-Item $OutApk | Select-Object FullName, Length, LastWriteTime
