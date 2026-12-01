Add-Type -AssemblyName System.Drawing

$appDir = "G:\Reverse\Rnes\app"
$tmpDir = Join-Path $env:TEMP "rnes-icon"
Remove-Item -Recurse -Force $tmpDir -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null

function Draw-RnesIcon($size) {
    $bmp = New-Object System.Drawing.Bitmap $size, $size
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.Clear([System.Drawing.Color]::Transparent)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::None

    $radius = [math]::Max(2, [int](14.0 * $size / 64.0))

    # Outer rounded rect (lighter coral)
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $path.AddArc(0, 0, $radius * 2, $radius * 2, 180, 90)
    $path.AddArc($size - $radius * 2, 0, $radius * 2, $radius * 2, 270, 90)
    $path.AddArc($size - $radius * 2, $size - $radius * 2, $radius * 2, $radius * 2, 0, 90)
    $path.AddArc(0, $size - $radius * 2, $radius * 2, $radius * 2, 90, 90)
    $path.CloseFigure()
    $outerBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 138, 148))
    $g.FillPath($outerBrush, $path)

    # Inner rounded rect (dark coral)
    $innerRect = New-Object System.Drawing.Rectangle 1, 1, ($size - 2), ($size - 2)
    $innerRadius = [math]::Max(1, $radius - 2)
    $innerPath = New-Object System.Drawing.Drawing2D.GraphicsPath
    $innerPath.AddArc($innerRect.Left, $innerRect.Top, $innerRadius * 2, $innerRadius * 2, 180, 90)
    $innerPath.AddArc($innerRect.Right - $innerRadius * 2, $innerRect.Top, $innerRadius * 2, $innerRadius * 2, 270, 90)
    $innerPath.AddArc($innerRect.Right - $innerRadius * 2, $innerRect.Bottom - $innerRadius * 2, $innerRadius * 2, $innerRadius * 2, 0, 90)
    $innerPath.AddArc($innerRect.Left, $innerRect.Bottom - $innerRadius * 2, $innerRadius * 2, $innerRadius * 2, 90, 90)
    $innerPath.CloseFigure()
    $innerBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 91, 108))
    $g.FillPath($innerBrush, $innerPath)

    # Blocky white "R" using same proportions as app_icon()
    $s = [double]$size / 64.0
    $brush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::White)
    $fill = {
        param($x0, $y0, $x1, $y1)
        $rx0 = [int]($x0 * $s); $ry0 = [int]($y0 * $s)
        $rx1 = [int]($x1 * $s); $ry1 = [int]($y1 * $s)
        $w = $rx1 - $rx0; if ($w -lt 1) { $w = 1 }
        $h = $ry1 - $ry0; if ($h -lt 1) { $h = 1 }
        $g.FillRectangle($brush, $rx0, $ry0, $w, $h)
    }
    &$fill 0.30 0.24 0.42 0.76   # stem
    &$fill 0.30 0.24 0.62 0.345  # top bar
    &$fill 0.60 0.24 0.70 0.51   # upper right
    &$fill 0.30 0.43 0.65 0.535  # middle bar
    &$fill 0.50 0.50 0.585 0.585 # diag small
    &$fill 0.555 0.565 0.64 0.65 # small diag
    &$fill 0.61 0.63 0.72 0.76   # right diag

    $g.Dispose()
    return $bmp
}

$sizes = @(16, 32, 48, 256)
$framePaths = @()

foreach ($size in $sizes) {
    $bmp = Draw-RnesIcon -size $size
    $pngPath = Join-Path $tmpDir "rnes_$size.png"
    $bmp.Save($pngPath, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    $framePaths += $pngPath
    Write-Output "Wrote $pngPath"
}

# Pack into ICO
$icoPath = Join-Path $appDir "assets\rnes.ico"
$stream = [System.IO.File]::Create($icoPath)
$writer = [System.IO.BinaryWriter]::new($stream)

# ICO header
$writer.Write([uint16]0)   # Reserved
$writer.Write([uint16]1)   # Type = icon
$writer.Write([uint16]$sizes.Length) # Count

$dirEntrySize = 16
$offset = 6 + $dirEntrySize * $sizes.Length

# Collect frame data
$frameData = @()
foreach ($framePath in $framePaths) {
    $bytes = [System.IO.File]::ReadAllBytes($framePath)
    $img = [System.Drawing.Image]::FromFile($framePath)
    $size = [int]$img.Width
    $img.Dispose()
    $frameData += [PSCustomObject]@{
        Width  = $size
        Height = $size
        BPP    = 32
        Data   = $bytes
        Offset = $offset
        Size   = $bytes.Length
    }
    $offset += $bytes.Length
}

# Directory entries
foreach ($f in $frameData) {
    $w = if ($f.Width -ge 256) { 0 } else { $f.Width }
    $h = if ($f.Height -ge 256) { 0 } else { $f.Height }
    $writer.Write([byte]$w)
    $writer.Write([byte]$h)
    $writer.Write([byte]0)
    $writer.Write([byte]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]$f.BPP)
    $writer.Write([uint32]$f.Size)
    $writer.Write([uint32]$f.Offset)
}

# Image data
foreach ($f in $frameData) {
    $writer.Write($f.Data, 0, [int]$f.Data.Length)
}

$writer.Dispose()
$stream.Dispose()
Remove-Item -Recurse -Force $tmpDir -ErrorAction SilentlyContinue

Write-Output "Created multi-resolution ICO: $icoPath"
