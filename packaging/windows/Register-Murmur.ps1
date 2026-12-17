# Make this installation available in Settings > Apps > Default apps.
# Preserve existing Mattermost preferences and other handlers.
[CmdletBinding()]
param(
    [string] $Executable = (Join-Path $PSScriptRoot 'murmur.exe'),
    [switch] $Unregister
)
$ErrorActionPreference = 'Stop'
$classes = 'HKCU:\Software\Classes\Murmur.URL'
$application = 'HKCU:\Software\Murmur\Capabilities'
$registered = 'HKCU:\Software\RegisteredApplications'
if ($Unregister) {
    if ((Get-ItemPropertyValue $registered Murmur -ErrorAction SilentlyContinue) -eq 'Software\Murmur\Capabilities') {
        Remove-ItemProperty $registered -Name Murmur
    }
    foreach ($key in $classes, $application) {
        if (Test-Path $key) { Remove-Item $key -Recurse }
    }
    return
}
$path = (Get-Item -LiteralPath $Executable).FullName
if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or [IO.Path]::GetFileName($path) -ne 'murmur.exe') {
    throw 'Select the full path of murmur.exe'
}
foreach ($key in $classes, "$classes\shell\open\command", "$classes\DefaultIcon",
                  $application, "$application\URLAssociations", $registered) {
    if (-not (Test-Path $key)) { New-Item $key -Force | Out-Null }
}
Set-Item $classes -Value 'URL:Mattermost link'
Set-ItemProperty $classes -Name 'URL Protocol' -Value ''
Set-Item "$classes\DefaultIcon" -Value ('"{0}",0' -f $path)
Set-Item "$classes\shell\open\command" -Value ('"{0}" "%1"' -f $path)
Set-ItemProperty $application -Name ApplicationName -Value 'Murmur'
Set-ItemProperty $application -Name ApplicationDescription -Value 'Native desktop chat for Mattermost'
Set-ItemProperty "$application\URLAssociations" -Name mattermost -Value 'Murmur.URL'
Set-ItemProperty $registered -Name Murmur -Value 'Software\Murmur\Capabilities'
