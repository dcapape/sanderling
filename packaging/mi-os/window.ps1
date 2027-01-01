# Checks that the browser opens as large as it was closed: window.ps1 PATH-TO-sanderling.exe
# Uses the data folder of the user, so run it only on a machine made for tests.
param([Parameter(Mandatory)] [string] $Program)
$ErrorActionPreference = 'Stop'

Add-Type @'
using System;
using System.Runtime.InteropServices;
public struct Rect { public int Left, Top, Right, Bottom; }
public static class Native {
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr w, int x, int y, int cx, int cy, bool paint);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w, int how);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr w);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr w, uint m, IntPtr a, IntPtr b);
}
'@

$data = Join-Path $env:LOCALAPPDATA 'Sanderling'
$file = Join-Path $data 'settings.json'
New-Item $data -ItemType Directory -Force | Out-Null
'{"zoom": 1.25}' | Set-Content $file

function Open-Browser {
    $script:browser = Start-Process $Program 'about:blank' -PassThru
    $null = $browser.Handle
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep 1
        $browser.Refresh()
        if ($browser.HasExited) { throw "it stopped with code $($browser.ExitCode)" }
        if ($browser.MainWindowHandle -ne 0) { break }
    }
    if ($browser.MainWindowHandle -eq 0) { throw 'no window came' }
    # The engine starts after the window is there.
    Start-Sleep 8
    $browser.MainWindowHandle
}
function Close-Browser($window) {
    [Native]::PostMessageW($window, 0x10, 0, 0) | Out-Null
    if (-not $browser.WaitForExit(60000)) { $browser.Kill(); throw 'it did not close' }
    Get-Content -Raw $file | ConvertFrom-Json
}
function Get-Size($window) {
    $area = New-Object Rect
    [Native]::GetClientRect($window, [ref] $area) | Out-Null
    "$($area.Right) x $($area.Bottom)"
}
function Assert-Same($what, $is, $wanted) {
    if ("$is" -ne "$wanted") { throw "${what}: $is, and not $wanted" }
    "ok   ${what}: $is"
}

$window = Open-Browser
"     at first: $(Get-Size $window)"
# The first time, it is maximized if the screen is small.
[Native]::ShowWindow($window, 9) | Out-Null
Start-Sleep 2
[Native]::MoveWindow($window, 40, 30, 820, 610, $true) | Out-Null
Start-Sleep 2
$size = Get-Size $window
$kept = Close-Browser $window
Assert-Same 'the size in the file' "$($kept.window_size[0]) x $($kept.window_size[1])" $size
Assert-Same 'maximized in the file' $kept.is_maximized $false
Assert-Same 'what was there stays' $kept.zoom 1.25

$window = Open-Browser
Assert-Same 'the size of the next window' (Get-Size $window) $size
[Native]::ShowWindow($window, 3) | Out-Null
Start-Sleep 2
# As when it is closed from the taskbar while it is minimized.
[Native]::ShowWindow($window, 6) | Out-Null
Start-Sleep 2
$kept = Close-Browser $window
Assert-Same 'maximized, then minimized' $kept.is_maximized $true
Assert-Same 'the size below that' "$($kept.window_size[0]) x $($kept.window_size[1])" $size

$window = Open-Browser
Assert-Same 'the next window is maximized' ([Native]::IsZoomed($window)) $true
[Native]::ShowWindow($window, 9) | Out-Null
Start-Sleep 2
Assert-Same 'the size it goes back to' (Get-Size $window) $size
$kept = Close-Browser $window
Assert-Same 'no longer maximized' $kept.is_maximized $false
