<#
.SYNOPSIS
    Asks for the passphrase of the signing key in a window. For signing.mjs,
    which reads the answer from the output, as Base64 of its UTF-8 text.
.PARAMETER MinLength
    Ask for a new passphrase, twice, with at least this many characters.
#>
[CmdletBinding()]
param([int]$MinLength = 0)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()

$isNew = $MinLength -gt 0
$form = [System.Windows.Forms.Form]@{
    Text = 'Betterlink signing key'; TopMost = $true; StartPosition = 'CenterScreen'
    FormBorderStyle = 'FixedDialog'; MaximizeBox = $false; MinimizeBox = $false
    AutoSize = $true; AutoSizeMode = 'GrowAndShrink'; Padding = 16
    Font = [System.Drawing.Font]::new('Segoe UI', 10)
}
$rows = [System.Windows.Forms.FlowLayoutPanel]@{
    FlowDirection = 'TopDown'; WrapContents = $false; AutoSize = $true; Dock = 'Fill'
}
$form.Controls.Add($rows)

function Add-Row($control) { $rows.Controls.Add($control); $control }
function Add-Field([string]$caption) {
    $null = Add-Row ([System.Windows.Forms.Label]@{ Text = $caption; AutoSize = $true })
    Add-Row ([System.Windows.Forms.TextBox]@{ Width = 380; UseSystemPasswordChar = $true; AccessibleName = $caption })
}

$first = Add-Field $(if ($isNew) { "Make up a passphrase, at least $MinLength characters:" } else { 'Passphrase of the signing key:' })
$second = if ($isNew) { Add-Field 'Type the same passphrase again:' }
$problem = Add-Row ([System.Windows.Forms.Label]@{ Text = ' '; AutoSize = $true; ForeColor = 'Firebrick' })
$button = Add-Row ([System.Windows.Forms.Button]@{
        Text = $(if ($isNew) { 'Create key' } else { 'Sign' }); AutoSize = $true; Padding = 4
    })
$form.AcceptButton = $button

$button.Add_Click({
        if ($isNew -and $first.Text.Length -lt $MinLength) {
            $problem.Text = "That is too short: $($first.Text.Length) of $MinLength characters."
        }
        elseif ($isNew -and $first.Text -cne $second.Text) { $problem.Text = 'The two are different.' }
        elseif ($first.Text) { $form.DialogResult = 'OK' }
    })
$form.Add_Shown({ $form.Activate(); $null = $first.Focus() })

if ($form.ShowDialog() -ne 'OK') { exit 1 }
[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($first.Text))
