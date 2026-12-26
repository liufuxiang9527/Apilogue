# Render all HTML mockups to 2x PNG screenshots using headless Chrome.
# Usage: powershell -ExecutionPolicy Bypass -File docs/design/render.ps1
$ErrorActionPreference = 'Continue' # Chrome writes progress to stderr; don't treat it as fatal.
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$mockups = Join-Path $root 'mockups'
$screens = Join-Path $root 'screens'
New-Item -ItemType Directory -Force -Path $screens | Out-Null

$chrome = @(
  'C:\Program Files\Google\Chrome\Application\chrome.exe',
  'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe',
  'C:\Program Files\Microsoft\Edge\Application\msedge.exe'
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $chrome) { throw 'Chrome or Edge not found.' }

$pages = @(
  '01-workspace-dark',
  '02-environments-light',
  '03-webdav-sync',
  '04-runner-tests',
  '05-import-light',
  '06-update-dialog',
  '07-appearance-theme'
)

foreach ($name in $pages) {
  $html = Join-Path $mockups "$name.html"
  $png = Join-Path $screens "$name.png"
  $url = 'file:///' + ($html -replace '\\', '/')
  if (Test-Path $png) { Remove-Item $png -Force }
  & $chrome --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=2 `
    --window-size=1600,1000 --virtual-time-budget=3000 --screenshot="$png" "$url" 2>&1 | Out-Null
  $tries = 0
  while (-not (Test-Path $png) -and $tries -lt 20) { Start-Sleep -Milliseconds 200; $tries++ }
  if (-not (Test-Path $png)) { Write-Error "Render failed: $name"; exit 1 }
  Write-Host "rendered $name.png"
}
