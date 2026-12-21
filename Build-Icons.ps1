# Compile the ZestDeck launcher mark to Windows and Store icon sizes.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$art = Join-Path $PSScriptRoot 'artwork'
$store = Join-Path $art 'store'
[IO.Directory]::CreateDirectory($store) | Out-Null
function New-BrandPng([int]$size) {
    $canvas = [Drawing.Bitmap]::new($size,$size)
    $g = [Drawing.Graphics]::FromImage($canvas)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'Half'
    $g.ScaleTransform($size/40.0,$size/40.0)
    $path = [Drawing.Drawing2D.GraphicsPath]::new()
    foreach ($arc in @(@(0,0,180),@(18,0,270),@(18,18,0),@(0,18,90))) {
        $path.AddArc($arc[0],$arc[1],22,22,$arc[2],90)
    }
    $path.CloseFigure()
    $navy = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#12243E'))
    $g.FillPath($navy,$path)
    $weight = if ($size -le 24) { 3.6 } else { 2.8 }
    $pen = [Drawing.Pen]::new([Drawing.ColorTranslator]::FromHtml('#65EBCE'),$weight)
    $pen.StartCap = 'Round'
    $pen.EndCap = 'Round'
    $pen.LineJoin = 'Round'
    foreach ($turn in 0,1) {
        $g.DrawLines($pen,[Drawing.PointF[]]@([Drawing.PointF]::new(9,15),[Drawing.PointF]::new(31,15),[Drawing.PointF]::new(25,9)))
        $g.TranslateTransform(40,40)
        $g.RotateTransform(180)
    }
    $stream = [IO.MemoryStream]::new()
    $canvas.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
    $bytes = $stream.ToArray()
    foreach ($resource in $stream,$pen,$navy,$path,$g,$canvas) { $resource.Dispose() }
    return ,$bytes
}
$sizes = 16,20,24,32,40,48,64,96,128,256
$icons = @{}
$memory = [IO.MemoryStream]::new()
$writer = [IO.BinaryWriter]::new($memory)
$writer.Write([uint16]0)
$writer.Write([uint16]1)
$writer.Write([uint16]$sizes.Count)
$offset = 6+16*$sizes.Count
foreach ($size in $sizes) {
    $icons[$size] = New-BrandPng $size
    $writer.Write([byte]($size%256))
    $writer.Write([byte]($size%256))
    $writer.Write([uint16]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]32)
    $writer.Write([int]$icons[$size].Length)
    $writer.Write([int]$offset)
    $offset += $icons[$size].Length
}
foreach ($size in $sizes) { $writer.Write([byte[]]$icons[$size]) }
[IO.File]::WriteAllBytes("$art/app.ico",$memory.ToArray())
$writer.Dispose()
$memory.Dispose()
[IO.File]::WriteAllBytes("$art/app.png",$icons[256])
foreach ($size in 44,50,150,300,1024) {
    [IO.File]::WriteAllBytes("$store/Logo$size.png",(New-BrandPng $size))
}
