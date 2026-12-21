param([ValidateSet('Windows','Android')][string]$Platform='Windows',[Parameter(Mandatory)][string]$Output)
$ErrorActionPreference='Stop'
$target = if ($Platform -eq 'Windows') { ((rustc -vV | Select-String '^host: ').Line -split ' ')[1] } else { 'aarch64-linux-android' }
$root = if ($Platform -eq 'Windows') { 'zest-gui' } else { 'zest-direct' }
$included = cargo tree --locked --target $target -p $root --edges normal --prefix none --format '{p}' --no-dedupe
if ($LASTEXITCODE) { throw 'Cannot read dependency tree' }
$packages = (cargo metadata --locked --format-version 1 --filter-platform $target | ConvertFrom-Json -AsHashtable -Depth 100).packages
if ($LASTEXITCODE) { throw 'Cannot read dependency metadata' }
[IO.Directory]::CreateDirectory($Output) | Out-Null
$list = foreach ($p in $packages) {
    $id = "$($p.name) v$($p.version)"
    if (!$p.source -or $id -notin $included) { continue }
    $files = @(Get-ChildItem -LiteralPath (Split-Path $p.manifest_path) -File | Where-Object Name -Match '^(LICEN[SC]E|NOTICE|COPYING|COPYRIGHT|UNLICENSE)')
    if ($p.name -eq 'epaint_default_fonts') {
        $files += @(Get-ChildItem -LiteralPath (Join-Path (Split-Path $p.manifest_path) 'fonts') -File -Filter '*.txt')
    }
    $supplement = switch -Regex ($id) {
        '^accesskit(_consumer|_windows|_winit)? v0\.(17\.1|26\.0|24\.1|23\.1)$' { 'accesskit' }
        '^(eframe|egui|egui_glow|egui-winit|ecolor|emath|epaint|epaint_default_fonts) v0\.31\.1$' { 'egui' }
        '^profiling v1\.0\.18$' { 'profiling' }
        '^clipboard-win v5\.5\.0$' { 'clipboard' }
        '^yasna v0\.5\.2$' { 'yasna' }
        '^winapi-x86_64-pc-windows-gnu v0\.4\.0$' { 'winapi' }
    }
    if ($supplement) {
        $files += @(Get-ChildItem -LiteralPath "$PSScriptRoot/docs/licenses" -Filter "$supplement-LICENSE*.txt" -File)
    }
    $dest = Join-Path $Output "$($p.name)-$($p.version)"
    [IO.Directory]::CreateDirectory($dest) | Out-Null
    foreach ($file in $files) { Copy-Item -LiteralPath $file.FullName -Destination $dest }
    $tag = if ($files.Count) { 'collected' } else { 'review' }
    "$id | $($p.license) | $tag"
}
if (!$list) { throw 'No licenses found' }
$list | Sort-Object | Set-Content "$Output\inventory.txt" -Encoding utf8
Write-Output "$Platform dependency records: $($list.Count)"
