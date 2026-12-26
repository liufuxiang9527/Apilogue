# Developer helper: launch the static prototype on a given screen/theme and capture its window.
# Usage: powershell -ExecutionPolicy Bypass -File scripts/shot.ps1 -Start env -Theme light -Out out.png
param(
  [string]$Start = "workspace",
  [string]$Theme = "dark",
  [string]$Out = "shot.png"
)
$ErrorActionPreference = "Continue"
Add-Type -AssemblyName System.Drawing
if (-not ("WinShot" -as [type])) {
  Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public class WinShot {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint nFlags);
}
'@
}
$exe = Join-Path (Split-Path -Parent $PSScriptRoot) "target\debug\apilogue-app.exe"
Get-Process apilogue-app -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 300
$env:APILOGUE_START = $Start
$env:APILOGUE_THEME = $Theme
# Isolated, clean local data dir so screenshots are deterministic.
$dataDir = Join-Path $env:TEMP "apilogue-shot-data"
Remove-Item $dataDir -Recurse -Force -ErrorAction SilentlyContinue
$env:APILOGUE_DATA_DIR = $dataDir
Remove-Item Env:APILOGUE_BASE_URL -ErrorAction SilentlyContinue
Start-Process -FilePath $exe | Out-Null
Start-Sleep -Seconds 4
$p = Get-Process apilogue-app -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $p) { Write-Error "apilogue-app did not start"; exit 1 }
$h = $p.MainWindowHandle
$r = New-Object WinShot+RECT
[WinShot]::GetWindowRect($h, [ref]$r) | Out-Null
$w = $r.Right - $r.Left
$hh = $r.Bottom - $r.Top
$bmp = New-Object System.Drawing.Bitmap $w, $hh
$g = [System.Drawing.Graphics]::FromImage($bmp)
$hdc = $g.GetHdc()
$ok = [WinShot]::PrintWindow($h, $hdc, 2)
$g.ReleaseHdc($hdc)
$g.Dispose()
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
Write-Host "captured ${w}x${hh} -> $Out"
Get-Process apilogue-app -ErrorAction SilentlyContinue | Stop-Process -Force
