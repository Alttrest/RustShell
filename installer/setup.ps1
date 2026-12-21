param(
    [Parameter(Mandatory=$true)][string]$Payload,
    [Parameter(Mandatory=$true)][string]$Installer,
    [Parameter(Mandatory=$true)][int]$ParentId,
    [Parameter(Mandatory=$true)][string]$ArkeDirectory,
    [string]$ValidationRoot = '',
    [switch]$Uninstall
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
function Show-SetupMessage([string]$Message, [string]$Title = 'RustShell') {
    if ($ValidationRoot) { [Console]::Error.WriteLine($Message); return }
    [System.Windows.Forms.MessageBox]::Show($Message, $Title) | Out-Null
}
function Get-RustShellFileSha256([string]$Path) {
    $sha = [System.Security.Cryptography.SHA256]::Create()
    $stream = [System.IO.File]::OpenRead($Path)
    try { return ([BitConverter]::ToString($sha.ComputeHash($stream))).Replace('-', '').ToLowerInvariant() }
    finally { $stream.Dispose(); $sha.Dispose() }
}
function Receive-RustFilesAsset([string]$Uri, [string]$Path, $Progress, $Status, $Bar, [int]$Index, [int]$Count, [string]$Name) {
    $Progress.Text = 'RustFiles indiriliyor'
    $Status.Text = "Bağlanıyor · $Name"
    $Bar.Style = 'Marquee'
    $Progress.Refresh()
    [System.Windows.Forms.Application]::DoEvents()
    $request = [System.Net.HttpWebRequest]::Create($Uri)
    $request.AllowAutoRedirect = $true
    $request.UserAgent = 'RustShell-Setup/7.3'
    $request.Timeout = 180000
    $request.ReadWriteTimeout = 180000
    $response = $null; $inputStream = $null; $outputStream = $null
    try {
        $response = $request.GetResponse()
        $total = $response.ContentLength
        $inputStream = $response.GetResponseStream()
        $outputStream = [IO.File]::Create($Path)
        $buffer = New-Object byte[] 131072
        $received = [long]0
        $clock = [Diagnostics.Stopwatch]::StartNew()
        if ($total -gt 0) { $Bar.Style = 'Continuous'; $Bar.Value = 0 }
        while (($read = $inputStream.Read($buffer,0,$buffer.Length)) -gt 0) {
            $outputStream.Write($buffer,0,$read)
            $received += $read
            if ($clock.ElapsedMilliseconds -ge 120) {
                if ($total -gt 0) {
                    $percent = [Math]::Min(100,[int](100.0*$received/$total))
                    $Bar.Value = $percent
                    $Status.Text = "$Index/$Count · $Name · $percent%"
                } else {
                    $Status.Text = "$Index/$Count · $Name · $([Math]::Round($received/1MB,1)) MB"
                }
                [System.Windows.Forms.Application]::DoEvents()
                $clock.Restart()
            }
        }
        if ($total -gt 0 -and $received -ne $total) { throw 'İndirme eksik kaldı.' }
    } finally {
        if ($outputStream) { $outputStream.Dispose() }
        if ($inputStream) { $inputStream.Dispose() }
        if ($response) { $response.Dispose() }
    }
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
        $arkeDir = Join-Path $dir 'RustFiles'
        foreach ($name in @('rustfiles.exe','RustFiles-source.zip','LICENSE','NOTICE','THIRD_PARTY_LICENSES.md','THIRD_PARTY_NOTICES.md')) {
            Remove-Item -LiteralPath (Join-Path $arkeDir $name) -Force -ErrorAction SilentlyContinue
        }
        if ((Test-Path -LiteralPath $arkeDir) -and -not (Get-ChildItem -LiteralPath $arkeDir -Force)) {
            Remove-Item -LiteralPath $arkeDir -Force
        }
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
    $form.Text = 'RustShell 7.3.3 Kurulum'
    $form.ClientSize = New-Object System.Drawing.Size(560, 400)
    $form.StartPosition = 'CenterScreen'
    $form.FormBorderStyle = 'FixedDialog'
    $form.MaximizeBox = $false
    $form.Font = New-Object System.Drawing.Font('Segoe UI', 10)
    $form.BackColor = [Drawing.Color]::FromArgb(245,248,252)
    $form.Icon = [System.Drawing.SystemIcons]::Application
    function Add-Label([string]$Text, [int]$X, [int]$Y, [int]$Width, [int]$Height) {
        $label = New-Object System.Windows.Forms.Label
        $label.Text = $Text
        $label.SetBounds($X,$Y,$Width,$Height)
        $form.Controls.Add($label)
        return $label
    }
    $brand = New-Object System.Windows.Forms.PictureBox
    $brand.SetBounds(20,14,44,44)
    $brand.SizeMode = 'StretchImage'
    $brand.Image = [Drawing.Image]::FromFile((Join-Path $ArkeDirectory 'brand.png'))
    $form.Controls.Add($brand)
    $heading = Add-Label 'RustShell' 76 12 460 38
    $heading.Font = New-Object System.Drawing.Font('Segoe UI', 19, [Drawing.FontStyle]::Bold)
    $heading.ForeColor = [Drawing.Color]::FromArgb(27,65,112)
    $culture = [Globalization.RegionInfo]::CurrentRegion.DisplayName
    $zone = [TimeZoneInfo]::Local.DisplayName
    Add-Label "Windows bölgesi · $culture" 76 49 460 23 | Out-Null
    Add-Label "Saat dilimi · $zone" 20 78 520 25 | Out-Null
    Add-Label 'Kurulum klasörü' 20 109 480 22 | Out-Null
    $folder = New-Object System.Windows.Forms.TextBox
    $folder.SetBounds(20,134,402,26)
    $folder.Text = Join-Path $env:LOCALAPPDATA 'Programs\RustShell'
    $form.Controls.Add($folder)
    $browse = New-Object System.Windows.Forms.Button
    $browse.Text = 'Gözat'
    $browse.SetBounds(430,132,90,30)
    $browse.Add_Click({
        $dialog = New-Object System.Windows.Forms.FolderBrowserDialog
        $dialog.SelectedPath = $folder.Text
        if ($dialog.ShowDialog() -eq 'OK') { $folder.Text = $dialog.SelectedPath }
    })
    $form.Controls.Add($browse)
    Add-Label 'Hava durumu şehri (boş bırakılırsa otomatik)' 20 170 520 24 | Out-Null
    $city = New-Object System.Windows.Forms.TextBox
    $city.SetBounds(20,196,500,26)
    $form.Controls.Add($city)
    $shortcut = New-Object System.Windows.Forms.CheckBox
    $shortcut.Text = 'Masaüstü kısayolu oluştur'
    $shortcut.SetBounds(20,232,310,26)
    $shortcut.Checked = $true
    $form.Controls.Add($shortcut)
    $replace = New-Object System.Windows.Forms.CheckBox
    $replace.Text = 'RustShell içinde Dosya Gezgini yerine RustFiles kullan'
    $replace.SetBounds(20,260,500,28)
    $replace.Checked = $false
    $form.Controls.Add($replace)
    Add-Label 'Windows sistem kabuğu değişmez.' 40 288 475 23 | Out-Null
    $install = New-Object System.Windows.Forms.Button
    $install.Text = 'Kur ve aç'
    $install.SetBounds(400,346,140,38)
    $install.BackColor = [Drawing.Color]::FromArgb(31,105,192)
    $install.ForeColor = [Drawing.Color]::White
    $install.FlatStyle = 'Flat'
    $install.DialogResult = [System.Windows.Forms.DialogResult]::OK
    $form.AcceptButton = $install
    $form.Controls.Add($install)
    foreach ($control in $form.Controls) {
        if ($control.Top -ge 78) { $control.Top += 166 }
    }
    $form.ClientSize = New-Object Drawing.Size(560,566)
    $gallery = New-Object Windows.Forms.PictureBox
    $gallery.SetBounds(20,78,520,159)
    $gallery.SizeMode = 'Zoom'
    $gallery.Image = [Drawing.Image]::FromFile((Join-Path $ArkeDirectory 'gallery.png'))
    $form.Controls.Add($gallery)
    if ($ValidationRoot) {
        $folder.Text = Join-Path $ValidationRoot 'Installed'
        $replace.Checked = $true
        $shortcut.Checked = $false
    } elseif ($form.ShowDialog() -ne 'OK') { exit 0 }
    if ($replace.Checked) {
        $consent = if ($ValidationRoot) { 'Yes' } else { [System.Windows.Forms.MessageBox]::Show(
            'RustFiles GitHub üzerinden indirilecek ve RustShell içindeki klasörler RustFiles ile açılacak. Windows sistem kabuğu değişmeyecek. Onaylıyor musunuz?',
            'Dosya yöneticisini değiştir', 'YesNo', 'Question', 'Button2') }
        if ($consent -ne 'Yes') { exit 0 }
        $manifest = Get-Content -LiteralPath (Join-Path $ArkeDirectory 'rustfiles-assets.json') -Raw | ConvertFrom-Json
        if (-not $manifest.assets -or $manifest.assets.Count -lt 2) { throw 'RustFiles indirme bildirimi eksik.' }
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        $ProgressPreference = 'SilentlyContinue'
        $progress = New-Object System.Windows.Forms.Form
        $progress.Text = 'RustFiles indiriliyor'
        $progress.ClientSize = New-Object Drawing.Size(540,232)
        $progress.StartPosition = 'CenterScreen'
        $progress.FormBorderStyle = 'FixedDialog'
        $progress.ControlBox = $false
        $status = New-Object System.Windows.Forms.Label
        $status.SetBounds(18,174,504,25)
        $progress.Controls.Add($status)
        $bar = New-Object System.Windows.Forms.ProgressBar
        $bar.SetBounds(18,203,504,18)
        $bar.Minimum = 0
        $bar.Maximum = 100
        $progress.Controls.Add($bar)
        $preview = New-Object Windows.Forms.PictureBox
        $preview.SetBounds(18,8,504,155)
        $preview.SizeMode = 'Zoom'
        $preview.Image = [Drawing.Image]::FromFile((Join-Path $ArkeDirectory 'gallery.png'))
        $progress.Controls.Add($preview)
        $progress.Show()
        try {
            $index = 0
            foreach ($asset in $manifest.assets) {
                $index++
                if ($asset.name -cnotmatch '^[A-Za-z0-9_.-]+$' -or $asset.sha256 -cnotmatch '^[a-fA-F0-9]{64}$') { throw "Geçersiz dosya bildirimi: $($asset.name)" }
                $status.Text = "İndiriliyor ve doğrulanıyor · $($asset.name)"
                [System.Windows.Forms.Application]::DoEvents()
                $file = Join-Path $ArkeDirectory $asset.name
                Receive-RustFilesAsset ($manifest.base + '/' + $asset.name) $file $progress $status $bar $index $manifest.assets.Count $asset.name
                if ((Get-RustShellFileSha256 $file) -ne $asset.sha256) { throw "RustFiles doğrulaması başarısız: $($asset.name)" }
                $bar.Style = 'Continuous'
                $bar.Value = 100
            }
        } finally { $progress.Close(); $progress.Dispose() }
    }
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
    $arkeDir = Join-Path $dir 'RustFiles'
    if ((Test-Path -LiteralPath $arkeDir) -and -not (Test-Path -LiteralPath $target)) {
        throw 'RustFiles folder already exists. Choose another installation folder.'
    }
    if ($replace.Checked) {
        [IO.Directory]::CreateDirectory($arkeDir) | Out-Null
        foreach ($asset in $manifest.assets) {
            Copy-Item -LiteralPath (Join-Path $ArkeDirectory $asset.name) -Destination (Join-Path $arkeDir $asset.name) -Force
        }
    }
    Copy-Item -LiteralPath $Payload -Destination $target -Force
    Copy-Item -LiteralPath $Installer -Destination (Join-Path $dir 'uninstall.exe') -Force
    $config = if ($ValidationRoot) { Join-Path $ValidationRoot 'Config' } else { Join-Path $env:LOCALAPPDATA 'RustShell' }
    [IO.Directory]::CreateDirectory($config) | Out-Null
    [IO.File]::WriteAllText((Join-Path $config 'file-manager.txt'), $(if ($replace.Checked) {'rustfiles'} else {'explorer'}))
    [IO.File]::WriteAllText((Join-Path $config 'weather-city.txt'), $city.Text.Trim(), (New-Object Text.UTF8Encoding($false)))
    Remove-Item -LiteralPath (Join-Path $config 'weather.json') -Force -ErrorAction SilentlyContinue
    if ($ValidationRoot) {
        foreach ($asset in $manifest.assets) {
            $installed = Join-Path $arkeDir $asset.name
            if (-not [IO.File]::Exists($installed) -or (Get-RustShellFileSha256 $installed) -ne $asset.sha256) { throw "Kurulu dosya doğrulanamadı: $($asset.name)" }
        }
        [IO.File]::WriteAllText((Join-Path $ValidationRoot 'validation-success.txt'), 'RustShell and RustFiles installed and verified.')
        exit 0
    }
    New-RustShellShortcut (Join-Path $programs 'RustShell.lnk') $target
    if ($shortcut.Checked) { New-RustShellShortcut (Join-Path $desktop 'RustShell.lnk') $target }
    New-Item -Path $uninstallKey -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name DisplayName -Value 'RustShell' -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name DisplayVersion -Value '7.3.3' -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name InstallLocation -Value $dir -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $uninstallKey -Name UninstallString -Value ('"' + (Join-Path $dir 'uninstall.exe') + '"') -PropertyType String -Force | Out-Null
    Start-Process -FilePath $target -WorkingDirectory $dir
    Show-SetupMessage 'RustShell was installed and started.'
} catch {
    if ($env:RUSTSHELL_SETUP_LOG) { [IO.File]::AppendAllText($env:RUSTSHELL_SETUP_LOG, ($_ | Out-String) + $_.ScriptStackTrace + ' ValidationRoot=' + $ValidationRoot); exit 1 }
    if ($ValidationRoot) { [IO.Directory]::CreateDirectory($ValidationRoot) | Out-Null; [IO.File]::WriteAllText((Join-Path $ValidationRoot 'validation-error.txt'), $_.ToString()); exit 1 }
    Show-SetupMessage ("Setup could not finish. " + $_.Exception.Message) 'RustShell error'
    exit 1
}
