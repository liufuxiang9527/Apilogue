# Render docs/design/icon/apilogue-icon.svg to PNG previews at every size and pack apilogue.ico.
# Usage: powershell -ExecutionPolicy Bypass -File docs\design\icon\render-icon.ps1
$ErrorActionPreference = 'Continue' # Chrome writes progress to stderr; don't treat it as fatal (same as docs/design/render.ps1).
$root = $PSScriptRoot
$svgPath = Join-Path $root 'apilogue-icon.svg'
$previewDir = Join-Path $root 'preview'
$icoPath = Join-Path $root 'apilogue.ico'
$sizes = @(16, 24, 32, 48, 64, 128, 256)
$masterSize = 1024

$chrome = @(
  'C:\Program Files\Google\Chrome\Application\chrome.exe',
  'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe',
  'C:\Program Files\Microsoft\Edge\Application\msedge.exe'
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $chrome) { throw 'Chrome or Edge not found.' }

New-Item -ItemType Directory -Force -Path $previewDir | Out-Null
$svgText = Get-Content -Raw -Encoding UTF8 $svgPath

function Render-Png([int]$size) {
  $png = Join-Path $previewDir "icon-$size.png"
  if (Test-Path $png) { Remove-Item $png -Force }
  $svg = $svgText -replace 'width="1024" height="1024"', ('width="' + $size + '" height="' + $size + '"')
  $html = Join-Path $previewDir "_render-$size.html"
  $body = @"
<!doctype html>
<html><head><meta charset="utf-8"><style>html,body{margin:0;padding:0;}svg{display:block;}</style></head>
<body>
$svg
</body></html>
"@
  [System.IO.File]::WriteAllText($html, $body, (New-Object System.Text.UTF8Encoding($false)))
  $url = 'file:///' + ($html -replace '\\', '/')
  & $chrome --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 --default-background-color=00000000 "--window-size=$size,$size" --virtual-time-budget=3000 --screenshot="$png" "$url" 2>&1 | Out-Null
  $tries = 0
  while (-not (Test-Path $png) -and $tries -lt 20) { Start-Sleep -Milliseconds 200; $tries++ }
  if (-not (Test-Path $png)) { throw "Render failed: $size" }
  Remove-Item $html -Force
  Write-Host "rendered icon-$size.png"
}

foreach ($size in ($sizes + $masterSize)) { Render-Png $size }

function Write-Ico([string]$path, [int[]]$icoSizes) {
  $images = @{}
  foreach ($s in $icoSizes) {
    $images[$s] = [System.IO.File]::ReadAllBytes((Join-Path $previewDir "icon-$s.png"))
  }
  $stream = [System.IO.File]::Create($path)
  $writer = New-Object System.IO.BinaryWriter($stream)
  # ICONDIR: reserved 0, type 1 (icon), entry count
  $writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]$icoSizes.Count)
  $offset = 6 + 16 * $icoSizes.Count
  foreach ($s in $icoSizes) {
    # Width / height byte: 0 means 256
    $dim = if ($s -ge 256) { 0 } else { $s }
    $writer.Write([byte]$dim); $writer.Write([byte]$dim)
    $writer.Write([byte]0); $writer.Write([byte]0)
    $writer.Write([uint16]1); $writer.Write([uint16]32)
    $writer.Write([uint32]$images[$s].Length); $writer.Write([uint32]$offset)
    $offset += $images[$s].Length
  }
  foreach ($s in $icoSizes) { $writer.Write($images[$s]) }
  $writer.Close()
  Write-Host "packed $(Split-Path -Leaf $path) ($($offset) bytes expected)"
}

Write-Ico $icoPath $sizes
Write-Host 'done.'