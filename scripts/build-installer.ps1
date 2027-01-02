<#
.SYNOPSIS
    Builds the setup file, target\installer\Betterlink-Setup-<version>.exe.
.DESCRIPTION
    Needs Rust, Node.js and Inno Setup 6.7 or newer:
    winget install JRSoftware.InnoSetup
.PARAMETER SkipBuild
    Package the programs that are already in target\release. Only for tests: a
    plain cargo build leaves local paths in them.
.PARAMETER Define
    Values to replace in betterlink.iss, as Name=Value. For tests.
#>
[CmdletBinding()]
param([switch]$SkipBuild, [string[]]$Define = @())
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

$repo = Split-Path $PSScriptRoot
$compiler = @(
    (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
if (-not $compiler) { throw 'Inno Setup was not found. Install it with: winget install JRSoftware.InnoSetup' }

if ($SkipBuild) { Build-Extension $repo } else { Build-Betterlink $repo }
Invoke-Checked 'The third-party notices check' { node (Join-Path $PSScriptRoot 'notices.mjs') --check }

Invoke-Checked 'The texts check' { node (Join-Path $PSScriptRoot 'texts.mjs') }
Invoke-Checked 'The texts of the setup' { node (Join-Path $PSScriptRoot 'texts.mjs') setup }
$defines = $Define | ForEach-Object { "/D$_" }
$script = Join-Path $repo 'installer\betterlink.iss'
Invoke-Checked 'Inno Setup' { & $compiler /Q $defines $script }

$setup = Get-ChildItem -LiteralPath (Join-Path $repo 'target\installer') -Filter '*.exe' |
    Sort-Object LastWriteTime | Select-Object -Last 1
Write-Host "$($setup.FullName)"
Write-Host "$([math]::Round($setup.Length / 1MB, 1)) MB, SHA-256 $((Get-FileHash -LiteralPath $setup.FullName).Hash)"
