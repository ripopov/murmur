# Run on a disposable Windows desktop. Never modify a developer's saved layout.
param([Parameter(Mandatory)][string]$Executable)
$ErrorActionPreference = 'Stop'
$layout = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'murmur\windows-v1.json'
if ($env:GITHUB_ACTIONS -ne 'true' -or (Test-Path -LiteralPath $layout)) {
    throw 'Window restoration checks require a fresh CI profile.'
}

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class MurmurWindowTest {
    [StructLayout(LayoutKind.Sequential)] public struct Bounds {
        public int Left, Top, Right, Bottom;
        public int Width { get { return Right - Left; } }
        public int Height { get { return Bottom - Top; } }
    }
    [DllImport("user32.dll")] public static extern bool MoveWindow(
        IntPtr window, int x, int y, int width, int height, bool repaint);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Bounds rect);
    public static Bounds Measure(IntPtr window) {
        Bounds r;
        if (!GetWindowRect(window, out r)) throw new InvalidOperationException("No window bounds");
        return r;
    }
}
'@

function Invoke-MurmurWindowCheck([string]$Step, [scriptblock]$Inspect) {
    $errors = Join-Path $env:RUNNER_TEMP "murmur-$Step.txt"
    $client = Start-Process -FilePath $Executable -PassThru -RedirectStandardError $errors
    try {
        for ($i=0; $i -lt 60; $i++) {
            Start-Sleep -Seconds 1
            $client.Refresh()
            if ($client.HasExited) { throw "Murmur exited before opening a window, exit code $($client.ExitCode)" }
            if (($i % 5) -eq 0) {
                $client | Select-Object Id, CPU, WorkingSet64, MainWindowHandle, MainWindowTitle | Format-List
            }
            if ($client.MainWindowTitle -eq "Murmur") { break }
        }
        if ($client.MainWindowTitle -ne "Murmur") { throw "No Murmur window" }
        Start-Sleep -Milliseconds 650
        & $Inspect $client.MainWindowHandle
        if (!$client.CloseMainWindow() -or !$client.WaitForExit(10000)) { throw "Murmur did not close" }
        if ($client.ExitCode -ne 0) { throw "Murmur returned $($client.ExitCode)" }
    } finally {
        if (!$client.HasExited) { Stop-Process -Id $client.Id }
        Get-Content -LiteralPath $errors -ErrorAction SilentlyContinue
    }
}

Invoke-MurmurWindowCheck 'position' {
    param($Window)
    if (![MurmurWindowTest]::MoveWindow($Window, 68, 87, 800, 600, $true)) {
        throw 'MoveWindow failed'
    }
    Start-Sleep -Milliseconds 600
    $script:original = [MurmurWindowTest]::Measure($Window)
    $script:original | Format-List
}
if (!(Test-Path -LiteralPath $layout)) { throw 'Window placement was not saved' }
Invoke-MurmurWindowCheck 'restore' {
    param($Window)
    $bounds = [MurmurWindowTest]::Measure($Window)
    $bounds | Format-List
    foreach ($field in @('Left','Top','Width','Height')) {
        if ([Math]::Abs($bounds.$field - $script:original.$field) -gt 10) {
            throw "Unexpected restored $field"
        }
    }
}
