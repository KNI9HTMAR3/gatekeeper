<#
.SYNOPSIS
    Removes Betterlink and restores the program that handled links before.
.PARAMETER RemoveData
    Also delete the settings and history in %APPDATA%\Gatekeeper, and the cache
    of the settings window.
#>
[CmdletBinding()]
param([switch]$RemoveData)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

if (Test-Path -LiteralPath (Join-Path $InstallDir 'unins000.exe')) {
    throw 'This copy was installed with the setup file. Uninstall it in Windows Settings > Apps > Installed apps.'
}
$paths = $Programs | ForEach-Object { Join-Path $InstallDir $_ }
$left = @($paths | Where-Object { Test-Path -LiteralPath $_ })

if ($left -and -not (Test-Path -LiteralPath (Join-Path $InstallDir $Daemon))) {
    # Without it links cannot be handed back, and would point at nothing.
    throw "$Daemon is missing from $InstallDir. Run install.ps1 again, then uninstall."
}
if ($left) {
    Assert-SettingsClosed
    Stop-Betterlink
    # First of all, so that links never point at a deleted program.
    Invoke-Daemon '--unregister'
    foreach ($path in $paths) {
        foreach ($file in $path, "$path.old", "$path.new") {
            if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file -Force -ErrorAction Continue }
        }
    }
    # Only if empty: anything else in it is not ours to delete.
    if (Test-Path -LiteralPath $ExtensionDir) { Remove-Item -LiteralPath $ExtensionDir -Recurse -Force -ErrorAction Continue }
    if (-not (Get-ChildItem -LiteralPath $InstallDir -Force)) { Remove-Item -LiteralPath $InstallDir }
    if ($paths | Where-Object { Test-Path -LiteralPath $_ }) {
        Write-Warning "Some programs are still in use. Delete $InstallDir later."
    } else {
        Write-Host 'Betterlink was removed.'
    }
} else {
    Write-Host "Betterlink is not installed in $InstallDir"
}

if ($RemoveData -and (Test-Path -LiteralPath $WebViewDir)) {
    Assert-SettingsClosed
    Remove-Item -LiteralPath $WebViewDir -Recurse -Force -Confirm:$false
    $parent = Split-Path $WebViewDir
    if (-not (Get-ChildItem -LiteralPath $parent -Force)) { Remove-Item -LiteralPath $parent }
    Write-Host 'The cache of the settings window was deleted.'
}
if ($RemoveData -and (Test-Path -LiteralPath $DataDir)) {
    # By name, in case the folder was redirected to one with other files.
    Get-ChildItem -LiteralPath $DataDir -File -Force |
        Where-Object { $name = $_.Name; $DataFiles | Where-Object { $name -like $_ } } |
        Remove-Item -Force -Confirm:$false
    $updates = Join-Path $DataDir 'updates'
    if (Test-Path -LiteralPath $updates) { Remove-Item -LiteralPath $updates -Recurse -Force -Confirm:$false }
    if (-not (Get-ChildItem -LiteralPath $DataDir -Force)) { Remove-Item -LiteralPath $DataDir }
    Write-Host 'Settings and history were deleted.'
}
