# Installs a Logos installer, starts the app, says which processor its processes run for, takes a
# picture of the screen, and runs the command on a model. For a person to look at afterwards.
param(
    [Parameter(Mandatory = $true)] [string] $Installer,
    [Parameter(Mandatory = $true)] [string] $Model,
    [Parameter(Mandatory = $true)] [string] $Picture
)
$ErrorActionPreference = "Stop"
$dir = Join-Path ([IO.Path]::GetTempPath()) "logos-look"
$p = Start-Process -FilePath (Resolve-Path $Installer).Path -ArgumentList @("/S", "/D=$dir") -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "the installer exited with $($p.ExitCode)" }

& (Join-Path $dir "logos.exe") check (Resolve-Path $Model).Path
Write-Host "logos check exited with $LASTEXITCODE (1 without NetLogo on the computer)"

$app = Start-Process -FilePath (Join-Path $dir "logos-app.exe") -ArgumentList "`"$((Resolve-Path $Model).Path)`"" -PassThru
Start-Sleep -Seconds 30
$app.Refresh()
if ($app.HasExited) { throw "the app exited with $($app.ExitCode)" }
Write-Host "window title: '$($app.MainWindowTitle)', responding: $($app.Responding)"

foreach ($q in Get-Process -Name "logos-app", "msedgewebview2" -ErrorAction SilentlyContinue) {
    $file = $q.Path
    if (-not $file) { continue }
    $b = New-Object byte[] 4096
    $s = [IO.File]::OpenRead($file); $null = $s.Read($b, 0, 4096); $s.Dispose()
    $m = [BitConverter]::ToUInt16($b, [BitConverter]::ToInt32($b, 0x3C) + 4)
    Write-Host ("{0} ({1}): program for 0x{2:X4}, {3:N0} MB" -f $q.Name, $q.Id, $m, ($q.WorkingSet64 / 1MB))
}

# The window itself, not the screen: a fresh runner shows Windows's own setup pages over everything.
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public struct Box { public int L, T, R, B; }
public static class Win {
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Box b);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint flags);
}
"@
$box = New-Object Box
$null = [Win]::GetWindowRect($app.MainWindowHandle, [ref]$box)
$image = New-Object System.Drawing.Bitmap ($box.R - $box.L), ($box.B - $box.T)
$g = [System.Drawing.Graphics]::FromImage($image)
$dc = $g.GetHdc()
$drawn = [Win]::PrintWindow($app.MainWindowHandle, $dc, 2) # 2: with what the web view drew
$g.ReleaseHdc($dc)
$image.Save($Picture)
Write-Host "window picture: $($image.Width) x $($image.Height), drawn: $drawn"
Stop-Process -Id $app.Id -Force
exit 0
