# Inspect only the synthetic Murmur window launched by desktop.py on CI.
param(
    [Parameter(Mandatory)][long]$WindowHandle,
    [Parameter(Mandatory)][int]$ClientId,
    [Parameter(Mandatory)][ValidateSet("Themes", "Color", "Review")][string]$Page
)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:MURMUR_DESKTOP_RUNNER -ne 'github-hosted') {
    throw 'The UI Automation test requires the hosted desktop fixture.'
}
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$expected = switch ($Page) {
    'Themes' { 'Mattermost themes', 'This team', 'All teams', 'Denim', 'Sapphire', 'Quartz',
               'Indigo', 'Onyx', 'Customize', 'Review changes' }
    'Color'  { 'Sidebar hex color' }
    'Review' { 'Save Custom to Mattermost? Only Studio will use this theme.',
               'Keep editing', 'Save & follow' }
}

# The initial UIA query activates AccessKit. The full tree arrives on a
# subsequent frame. Refresh the descendants without changing keyboard focus.
$timer = [System.Diagnostics.Stopwatch]::StartNew()
do {
    $root = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$WindowHandle)
    if ($null -eq $root -or $root.Current.ProcessId -ne $ClientId) {
        throw 'The test window is no longer owned by Murmur.'
    }
    $nodes = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants,
                           [System.Windows.Automation.Condition]::TrueCondition)
    $names = foreach ($node in $nodes) { $node.Current.Name }
    $missing = @($expected | Where-Object { $names -cnotcontains $_ })
    if ($missing.Count -eq 0) {
        Write-Output "Windows UI Automation found the expected $Page controls"
        return
    }
    Start-Sleep -Milliseconds 200
} while ($timer.Elapsed.TotalSeconds -lt 12)
throw "UI Automation did not find $($missing -join ', ') among $($nodes.Count) descendants"
