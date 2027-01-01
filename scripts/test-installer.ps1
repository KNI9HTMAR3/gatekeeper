<#
.SYNOPSIS
    Installs, updates and uninstalls a test copy built from target\release.
.DESCRIPTION
    The copy has its own identity, folders and registry key, so an installed
    Betterlink and its data are not touched.
#>
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot
$name = "GatekeeperTest$PID"
$root = Join-Path ([IO.Path]::GetTempPath()) $name
$app = Join-Path $root 'app'
$data = Join-Path $root 'data'
$cache = Join-Path $root 'cache'
$registry = "Software\$name"
$command = "HKCU:\$registry\Software\Classes\Gatekeeper.Url\shell\open\command"
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$($name)_is1"
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) "$name.lnk"
$TimeoutMs = 60000
$script:failed = 0

function Test-That([string]$What, [bool]$Is) {
    if (-not $Is) { $script:failed++ }
    Write-Host ('{0} {1}' -f $(if ($Is) { 'ok  ' } else { 'FAIL' }), $What)
}
function Invoke-Setup([string]$Program, [string[]]$More = @()) {
    # Not -Wait: that would also wait for the background program it starts.
    $process = Start-Process -FilePath $Program -PassThru -ArgumentList (@('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART') + $More)
    $null = $process.Handle
    if (-not $process.WaitForExit($TimeoutMs)) { throw "$Program did not finish" }
    $process.ExitCode
}
function Invoke-Uninstall([string[]]$More = @()) {
    $program = Join-Path $app 'unins000.exe'
    $code = Invoke-Setup $program $More
    # It continues from a copy of itself for a moment.
    for ($i = 0; $i -lt 50 -and (Test-Path -LiteralPath $program); $i++) { Start-Sleep -Milliseconds 100 }
    $code
}
function Get-Daemon { Get-Process gatekeeperd -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq (Join-Path $app 'gatekeeperd.exe') } }
function Get-SettingsWindow { Get-Process gatekeeper-settings -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq (Join-Path $app 'gatekeeper-settings.exe') } }
function Wait-Daemon {
    for ($i = 0; $i -lt 100 -and -not (Get-Daemon); $i++) { Start-Sleep -Milliseconds 100 }
    Get-Daemon
}
function Get-BridgeFile { (Get-ItemProperty -LiteralPath "HKCU:\$registry\Software\Google\Chrome\NativeMessagingHosts\app.gatekeeper.bridge" -ErrorAction SilentlyContinue).'(default)' }
function Get-Handler { (Get-ItemProperty -LiteralPath $command -ErrorAction SilentlyContinue).'(default)' }

$redirects = @{ GATEKEEPER_DATA_DIR = $data; GATEKEEPER_PIPE = $name; GATEKEEPER_REGISTRY_ROOT = $registry }
$before = @{}
foreach ($key in $redirects.Keys) {
    $before[$key] = [Environment]::GetEnvironmentVariable($key)
    [Environment]::SetEnvironmentVariable($key, $redirects[$key])
}
$setup = $renamed = $null
try {
    & (Join-Path $PSScriptRoot 'build-installer.ps1') -SkipBuild -Define "AppId=$name", "AppName=$name", "CacheDir=$cache", "SettingsMutex=$name"
    $setup = (Get-ChildItem -LiteralPath (Join-Path $repo 'target\installer') -Filter "$name-Setup-*.exe").FullName
    $folder = "/DIR=`"$app`""
    New-Item -ItemType Directory -Force "$cache\EBWebView", $data | Out-Null
    # Something else handled links before.
    New-Item -Path $command -Force | Out-Null
    $earlier = "`"$env:WINDIR\explorer.exe`" `"%1`""
    Set-Item -LiteralPath $command -Value $earlier

    Test-That 'installs' ((Invoke-Setup $setup $folder) -eq 0)
    $same = 'gatekeeper-shim.exe', 'gatekeeper-bridge.exe', 'gatekeeperd.exe', 'gatekeeper-settings.exe' | Where-Object {
        (Get-FileHash -LiteralPath "$app\$_").Hash -eq (Get-FileHash -LiteralPath "$repo\target\release\$_").Hash }
    Test-That 'all four programs are the built ones' ($same.Count -eq 4)
    Test-That 'licences are included' ((Test-Path "$app\LICENSE.txt") -and (Test-Path "$app\THIRD-PARTY-NOTICES.txt"))
    Test-That 'links go to it' ((Get-Handler) -eq "`"$app\gatekeeper-shim.exe`" `"%1`"")
    $about = Get-BridgeFile
    Test-That 'browsers find the bridge' ($about -and (Get-Content -LiteralPath $about -Raw | ConvertFrom-Json).path -eq "$app\gatekeeper-bridge.exe")
    Test-That 'has the browser extension' (Test-Path -LiteralPath "$app\extension\manifest.json")
    Test-That 'listed under installed apps' ((Get-ItemProperty $entry).DisplayName -eq $name)
    Test-That 'has a Start menu entry' (Test-Path -LiteralPath $shortcut)
    $first = Wait-Daemon
    Test-That 'runs in the background' ($null -ne $first)

    '{"mine":1}' | Set-Content -LiteralPath "$data\config.json" -Encoding ascii
    'x' | Set-Content -LiteralPath "$data\not-ours.txt"
    $mutex = New-Object Threading.Mutex($false, $name)
    Test-That 'refuses while the settings window is open' ((Invoke-Setup $setup $folder) -ne 0)
    Test-That 'and leaves the running one alone' ((Get-Daemon).Id -eq $first.Id)
    $mutex.Dispose()

    # As if a browser with the extension were open.
    $id = (Get-Content -LiteralPath (Join-Path $repo 'extension\id.json') -Raw | ConvertFrom-Json).chromium
    $info = New-Object Diagnostics.ProcessStartInfo "$app\gatekeeper-bridge.exe", "chrome-extension://$id/"
    $info.UseShellExecute = $false
    $info.RedirectStandardInput = $info.RedirectStandardOutput = $true
    $browserSide = [Diagnostics.Process]::Start($info)
    Test-That 'the bridge keeps running for a browser' (-not $browserSide.WaitForExit(500))
    Test-That 'updates while running' ((Invoke-Setup $setup) -eq 0)
    $second = Wait-Daemon
    Test-That 'the bridge was replaced' ($browserSide.WaitForExit(1000))
    Test-That 'restarted from the same folder' ($second -and $second.Id -ne $first.Id)
    Test-That 'does not open a window by itself' ($null -eq (Get-SettingsWindow))
    Test-That 'updates from the settings window' ((Invoke-Setup $setup '/SHOWUPDATES=1') -eq 0)
    for ($i = 0; $i -lt 100 -and -not (Get-SettingsWindow); $i++) { Start-Sleep -Milliseconds 100 }
    $window = Get-SettingsWindow
    Test-That 'and opens that window again' ($null -ne $window)
    $window | Stop-Process -Force
    $second = Wait-Daemon
    Test-That 'settings survive the update' ((Get-Content -LiteralPath "$data\config.json") -eq '{"mine":1}')

    Move-Item -LiteralPath "$app\gatekeeperd.exe" -Destination "$root\aside.exe" -Force -ErrorAction SilentlyContinue
    if (-not (Test-Path "$root\aside.exe")) { throw 'The background program could not be moved' }
    $null = Invoke-Setup "$app\unins000.exe"
    Start-Sleep 2
    Test-That 'does not uninstall halfway when a part is missing' ((Test-Path "$app\gatekeeper-shim.exe") -and (Test-Path $entry) -and (Get-Handler) -like '*gatekeeper-shim.exe*')
    Get-Process gatekeeperd -ErrorAction SilentlyContinue | Where-Object { $_.Id -eq $second.Id } | Stop-Process -Force
    Test-That 'setup repairs it' ((Invoke-Setup $setup) -eq 0 -and (Test-Path "$app\gatekeeperd.exe"))
    $null = Wait-Daemon

    Test-That 'uninstalls' ((Invoke-Uninstall) -eq 0)
    Test-That 'stopped' ($null -eq (Get-Daemon))
    Test-That 'folder, entry and shortcut are gone' (-not ((Test-Path $app) -or (Test-Path $entry) -or (Test-Path -LiteralPath $shortcut)))
    Test-That 'browsers forget the bridge' ($null -eq (Get-BridgeFile))
    Test-That 'links go back to the earlier program' ((Get-Handler) -eq $earlier)
    Test-That 'data stays unless asked' ((Test-Path "$data\config.json") -and (Test-Path "$cache\EBWebView"))

    Test-That 'installs again' ((Invoke-Setup $setup $folder) -eq 0)
    $null = Wait-Daemon
    New-Item -ItemType Directory -Force "$data\updates" | Out-Null
    'x' | Set-Content -LiteralPath "$data\updates\setup.exe"
    Test-That 'uninstalls with data' ((Invoke-Uninstall '/REMOVEDATA=1') -eq 0)
    Test-That 'data and cache are gone' (-not ((Test-Path "$data\config.json") -or (Test-Path "$data\gatekeeper.log") -or (Test-Path "$data\update*") -or (Test-Path $cache)))
    Test-That 'a file that is not ours stays' (Test-Path "$data\not-ours.txt")

    & (Join-Path $PSScriptRoot 'build-installer.ps1') -SkipBuild -Define "AppId=$name", "AppName=${name}New", "OldName=$name", "CacheDir=$cache", "SettingsMutex=$name"
    $renamed = (Get-ChildItem -LiteralPath (Join-Path $repo 'target\installer') -Filter "${name}New-Setup-*.exe").FullName
    $newShortcut = $shortcut -replace '\.lnk$', 'New.lnk'
    $null = Invoke-Setup $setup $folder
    $null = Wait-Daemon
    Test-That 'updates to a new name' ((Invoke-Setup $renamed) -eq 0 -and $null -ne (Wait-Daemon))
    Test-That 'in the same folder' ((Get-Handler) -eq "`"$app\gatekeeper-shim.exe`" `"%1`"" -and (Get-ItemProperty $entry).DisplayName -eq "${name}New")
    Test-That 'with one Start menu entry' ((Test-Path -LiteralPath $newShortcut) -and -not (Test-Path -LiteralPath $shortcut))
    Test-That 'and uninstalls' ((Invoke-Uninstall) -eq 0 -and -not ((Test-Path $app) -or (Test-Path $entry) -or (Test-Path -LiteralPath $newShortcut)))
} finally {
    if (Test-Path "$app\unins000.exe") { $null = Invoke-Uninstall '/REMOVEDATA=1' }
    Get-Daemon | Stop-Process -Force
    if (Test-Path "HKCU:\$registry") { Remove-Item "HKCU:\$registry" -Recurse -Force }
    foreach ($file in $setup, $renamed) { if ($file) { Remove-Item -LiteralPath $file -Force } }
    if (Test-Path -LiteralPath $root) { Remove-Item -LiteralPath $root -Recurse -Force }
    foreach ($key in $before.Keys) { [Environment]::SetEnvironmentVariable($key, $before[$key]) }
}
if ($script:failed) { Write-Host "$script:failed FAILED"; exit 1 }
Write-Host 'ALL OK'
