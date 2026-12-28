# Shared by the install and build scripts.

$Daemon = 'gatekeeperd.exe'
$SettingsApp = 'gatekeeper-settings.exe'
$Programs = @('gatekeeper-shim.exe', $Daemon, $SettingsApp)
# Everything the programs write. previous-handler.txt is missing on purpose: it
# only remains if that command could not be restored.
$DataFiles = @('config.json*', 'config.lock', 'history.db*', 'history-imported', 'pending-history*', 'gatekeeper.log*', 'update.json*', 'update.lock')
# Exit code of --unregister when the earlier program could not be restored.
$PreviousIsGone = 2
$InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\Gatekeeper'
# Cache of the settings window, written by WebView2.
$WebViewDir = Join-Path $env:LOCALAPPDATA 'app.gatekeeper.settings\EBWebView'
$DataDir = if ($env:GATEKEEPER_DATA_DIR) { $env:GATEKEEPER_DATA_DIR } else { Join-Path $env:APPDATA 'Gatekeeper' }

function Invoke-Daemon {
    # The daemon has no console: wait for it and check how it ended.
    # A backslash before the closing quote would escape it, so double it.
    $quoted = $args | ForEach-Object { '"{0}"' -f ($_ -replace '(\\+)$', '$1$1') }
    $process = Start-Process -FilePath (Join-Path $InstallDir $Daemon) -ArgumentList $quoted -Wait -PassThru
    if ($process.ExitCode -eq $PreviousIsGone) {
        Write-Warning "The program that opened links before no longer exists. Its command is noted in $(Join-Path $DataDir 'previous-handler.txt')"
    } elseif ($process.ExitCode -ne 0) {
        throw "gatekeeperd $($args[0]) failed. See $(Join-Path $DataDir 'gatekeeper.log')"
    }
}

function Stop-Gatekeeper {
    if (Test-Path -LiteralPath (Join-Path $InstallDir $Daemon)) { Invoke-Daemon '--stop' }
}

function Assert-SettingsClosed {
    $path = Join-Path $InstallDir $SettingsApp
    $open = Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($SettingsApp)) -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $path }
    if ($open) { throw 'Close the Gatekeeper settings window first, so that no edits are lost.' }
}

function Invoke-Checked {
    param([string]$What, [scriptblock]$Command)
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "$What failed" }
}

function Build-Gatekeeper {
    param([string]$Repo)
    Push-Location (Join-Path $Repo 'apps\settings')
    $before = $env:CARGO_ENCODED_RUSTFLAGS
    try {
        # Programs contain the source paths, and with them the name of whoever
        # built them. This replaces the flags in .cargo\config.toml, so repeat those.
        $env:CARGO_ENCODED_RUSTFLAGS = @('-Ctarget-feature=+crt-static', "--remap-path-prefix=$env:USERPROFILE=home",
            "--remap-path-prefix=$Repo=gatekeeper") -join [char]0x1f
        Invoke-Checked 'npm ci' { npm ci }
        Invoke-Checked 'The settings build' { npx tauri build --no-bundle }
        Set-Location $Repo
        Invoke-Checked 'The router build' { cargo build --release -p gatekeeper-shim -p gatekeeperd }
        Assert-NoLocalPaths $Repo
    } finally {
        $env:CARGO_ENCODED_RUSTFLAGS = $before
        Pop-Location
    }
}

function Assert-NoLocalPaths {
    param([string]$Repo)
    foreach ($name in $Programs) {
        $bytes = [IO.File]::ReadAllBytes((Join-Path $Repo "target\release\$name"))
        # Text is stored with one or two bytes per character.
        $text = [Text.Encoding]::GetEncoding(28591).GetString($bytes) -replace "`0", ''
        foreach ($path in $env:USERPROFILE, $Repo) {
            foreach ($form in $path, $path.Replace('\', '/'), $path.Replace('\', '\\')) {
                if ($text.IndexOf($form, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "$name contains the local path $path" }
            }
        }
    }
}

function Install-Programs {
    # Copy everything first and then swap by renaming, which also works while a
    # link is just being opened. Links never meet a missing or half-copied file.
    param([string]$Source)
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    foreach ($name in $Programs) {
        Copy-Item -LiteralPath (Join-Path $Source $name) -Destination (Join-Path $InstallDir "$name.new") -Force
    }
    Stop-Gatekeeper
    $swapped = @()
    try {
        foreach ($name in $Programs) {
            $target = Join-Path $InstallDir $name
            Remove-Item -LiteralPath "$target.old" -Force -ErrorAction SilentlyContinue
            if (Test-Path -LiteralPath $target) { Move-Item -LiteralPath $target -Destination "$target.old" -Force }
            $swapped += $target
            Move-Item -LiteralPath "$target.new" -Destination $target
        }
    } catch {
        foreach ($target in $swapped) {
            if (Test-Path -LiteralPath "$target.old") { Move-Item -LiteralPath "$target.old" -Destination $target -Force }
        }
        throw
    }
    # One that is still running is cleaned up by the next install.
    foreach ($name in $Programs) {
        Remove-Item -LiteralPath (Join-Path $InstallDir "$name.old") -Force -ErrorAction SilentlyContinue
    }
}

function Start-Gatekeeper {
    $path = Join-Path $InstallDir $Daemon
    if (Test-Path -LiteralPath $path) { Start-Process -FilePath $path -ArgumentList '--background' }
}
