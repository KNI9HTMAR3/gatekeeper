<#
.SYNOPSIS
    Installs Betterlink for the current user.
.DESCRIPTION
    Copies the built programs to %LOCALAPPDATA%\Programs\Betterlink and imports
    the settings and history of the Python version, whose files stay as they are.
    Links keep opening the way they do now unless -Register is given.
.PARAMETER Register
    Send links to this version. The command registered before is noted, and
    uninstall.ps1 restores it.
.PARAMETER Build
    Build the programs first. Needs Rust and Node.js.
.PARAMETER ImportFrom
    Folder with the config.json and history.json to import. Default: this repository.
#>
[CmdletBinding()]
param(
    [switch]$Register,
    [switch]$Build,
    [string]$ImportFrom
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

$repo = Split-Path $PSScriptRoot
# Not a parameter default: Windows PowerShell has no $PSScriptRoot there yet.
if (-not $ImportFrom) { $ImportFrom = $repo }
if ($Build) { Build-Betterlink $repo }

$built = Join-Path $repo 'target\release'
$missing = $Programs | Where-Object { -not (Test-Path -LiteralPath (Join-Path $built $_)) }
if ($missing) { throw "Not built yet: $($missing -join ', '). Run this again with -Build." }

Assert-SettingsClosed
try {
    Install-Programs $built
    Write-Host "Installed to $InstallDir"

    Invoke-Daemon '--import' (Resolve-Path -LiteralPath $ImportFrom).ProviderPath
    Write-Host 'Settings and history are in place.'

    if ($Register) {
        Invoke-Daemon '--register'
        Write-Host 'Links now open through this version.'
    } else {
        Write-Host 'Which program opens links was not changed. Use -Register to switch.'
    }
} finally {
    # Also after a failure, so that an earlier installation keeps working.
    Start-Betterlink
}
Write-Host 'Betterlink is running in the notification area.'
