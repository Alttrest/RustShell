param(
    [Parameter(Mandatory=$true)][string]$Payload,
    [Parameter(Mandatory=$true)][string]$Installer,
    [Parameter(Mandatory=$true)][int]$ParentId,
    [switch]$Uninstall
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
function Show-SetupMessage([string]$Message, [string]$Title = 'RustShell') {
    [System.Windows.Forms.MessageBox]::Show($Message, $Title) | Out-Null
}
$uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\RustShell'
$programs = [Environment]::GetFolderPath('Programs')
$desktop = [Environment]::GetFolderPath('DesktopDirectory')
function New-RustShellShortcut([string]$Link, [string]$Target) {
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($Link)
    $shortcut.TargetPath = $Target
    $shortcut.WorkingDirectory = [IO.Path]::GetDirectoryName($Target)
    $shortcut.Save()
}
try {
    if ($Uninstall) {
        $answer = [System.Windows.Forms.MessageBox]::Show('Uninstall RustShell? Your user settings will be kept.', 'Uninstall RustShell', 'YesNo', 'Question')
        if ($answer -ne 'Yes') { exit 0 }
        $dir = [IO.Path]::GetDirectoryName($Installer)
        $registered = (Get-ItemProperty -Path $uninstallKey -ErrorAction SilentlyContinue).InstallLocation
        if (-not $registered -or [IO.Path]::GetFullPath($registered) -ne [IO.Path]::GetFullPath($dir)) {
            throw 'The uninstaller is outside the registered installation folder.'
        }
        $target = Join-Path $dir 'RustShell.exe'
        Get-Process -ErrorAction SilentlyContinue | Where-Object {
            try { $_.Path -eq $target } catch { $false }
        } | Stop-Process -Force
        Remove-Item -LiteralPath $target -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath (Join-Path $programs 'RustShell.lnk') -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath (Join-Path $desktop 'RustShell.lnk') -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $uninstallKey -Recurse -Force -ErrorAction SilentlyContinue
        # The running uninstaller can be removed after its parent exits.
        $escaped = $Installer.Replace("'", "''")
        $escapedDir = $dir.Replace("'", "''")
        $cleanup = "Wait-Process -Id $ParentId -ErrorAction SilentlyContinue; Remove-Item -LiteralPath '$escaped' -Force -ErrorAction SilentlyContinue; if ((Test-Path -LiteralPath '$escapedDir') -and -not (Get-ChildItem -LiteralPath '$escapedDir' -Force)) { Remove-Item -LiteralPath '$escapedDir' -Force }"
        $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($cleanup))
        Start-Process powershell.exe -WindowStyle Hidden -ArgumentList "-NoProfile -EncodedCommand $encoded"
        Show-SetupMessage 'RustShell was uninstalled.'
        exit 0
    }
    $form = New-Object System.Windows.Forms.Form
    $form.Text = 'RustShell 7.1.1 Setup'
    $form.ClientSize = New-Object System.Drawing.Size(540, 322)
    $form.StartPosition = 'CenterScreen'
    $form.FormBorderStyle = 'FixedDialog'
    $form.MaximizeBox = $false
    $form.Font = New-Object System.Drawing.Font('Segoe UI', 10)
    function Add-Label([string]$Text, [int]$X, [int]$Y, [int]$Width, [int]$Height) {
        $label = New-Object System.Windows.Forms.Label
        $label.Text = $Text
        $label.SetBounds($X,$Y,$Width,$Height)
        $form.Controls.Add($label)
        return $label
    }
    $heading = Add-Label 'RustShell' 20 14 480 32
    $heading.Font = New-Object System.Drawing.Font('Segoe UI', 19, [Drawing.FontStyle]::Bold)
    $culture = [Globalization.RegionInfo]::CurrentRegion.DisplayName
    $zone = [TimeZoneInfo]::Local.DisplayName
    Add-Label "Windows region · $culture" 20 52 500 23 | Out-Null
    Add-Label "Time zone · $zone" 20 75 500 25 | Out-Null
    Add-Label 'Installation folder' 20 109 480 22 | Out-Null
    $folder = New-Object System.Windows.Forms.TextBox
    $folder.SetBounds(20,134,402,26)
    $folder.Text = Join-Path $env:LOCALAPPDATA 'Programs\RustShell'
    $form.Controls.Add($folder)
    $browse = New-Object System.Windows.Forms.Button
    $browse.Text = 'Browse'
    $browse.SetBounds(430,132,90,30)
    $browse.Add_Click({
        $dialog = New-Object System.Windows.Forms.FolderBrowserDialog
        $dialog.SelectedPath = $folder.Text
        if ($dialog.ShowDialog() -eq 'OK') { $folder.Text = $dialog.SelectedPath }
    })
    $form.Controls.Add($browse)
    Add-Label 'Weather city (leave blank to detect by IP)' 20 170 500 24 | Out-Null
    $city = New-Object System.Windows.Forms.TextBox
    $city.SetBounds(20,196,500,26)
    $form.Controls.Add($city)
    $shortcut = New-Object System.Windows.Forms.CheckBox
    $shortcut.Text = 'Create a desktop shortcut'
    $shortcut.SetBounds(20,232,310,26)
    $shortcut.Checked = $true
    $form.Controls.Add($shortcut)
    $install = New-Object System.Windows.Forms.Button
    $install.Text = 'Install and open'
    $install.SetBounds(385,274,135,34)
    $install.DialogResult = [System.Windows.Forms.DialogResult]::OK
    $form.AcceptButton = $install
    $form.Controls.Add($install)
    if ($form.ShowDialog() -ne 'OK') { exit 0 }
    if ([string]::IsNullOrWhiteSpace($folder.Text)) { throw 'The installation folder cannot be empty.' }
    $dir = [IO.Path]::GetFullPath($folder.Text)
    $target = Join-Path $dir 'RustShell.exe'
    if ([IO.Path]::GetFullPath($Installer) -eq $target) { throw 'Choose a different installation folder.' }
    if (Test-Path -LiteralPath $target) {
        $registered = (Get-ItemProperty -Path $uninstallKey -ErrorAction SilentlyContinue).InstallLocation
        if (-not $registered -or [IO.Path]::GetFullPath($registered) -ne $dir) {
            throw 'RustShell.exe already exists in this folder. Choose another folder.'
        }
    }
    Get-Process -ErrorAction SilentlyContinue | Where-Object {
        try { $_.Path -eq $target } catch { $false }
    } | Stop-Process -Force
    [IO.Directory]::CreateDirectory($dir) | Out-Null
    Copy-Item -LiteralPath $Payload -Destination $target -Force
    Copy-Item -LiteralPath $Installer -Destination (Join-Path $dir 'uninstall.exe') -Force
    $config = Join-Path $env:LOCALAPPDATA 'RustShell'
    [IO.Directory]::CreateDirectory($config) | Out-Null
    [IO.File]::WriteAllText((Join-Path $config 'weather-city.txt'), $city.Text.Trim(), (New-Object Text.UTF8Encoding($false)))
    Remove-Item -LiteralPath (Join-Path $config 'weather.json') -Force -ErrorAction SilentlyContinue
    New-RustShellShortcut (Join-Path $programs 'RustShell.lnk') $target
    if ($shortcut.Checked) { New-RustShellShortcut (Join-Path $desktop 'RustShell.lnk') $target }
    New-Item -Path $uninstallKey -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name DisplayName -Value 'RustShell' -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name DisplayVersion -Value '7.1.1' -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name InstallLocation -Value $dir -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name UninstallString -Value ('"' + (Join-Path $dir 'uninstall.exe') + '"') -PropertyType String -Force | Out-Null
    Start-Process -FilePath $target -WorkingDirectory $dir
    Show-SetupMessage 'RustShell was installed and started.'
} catch {
    Show-SetupMessage ("Setup could not finish. " + $_.Exception.Message) 'RustShell error'
    exit 1
}
