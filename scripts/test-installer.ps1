param([string]$Iscc = 'ISCC.exe')
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$root = (Get-Location).Path
$id = 'SapphirePackagingTest-' + [guid]::NewGuid().ToString('N')
$test = Join-Path $root "target/$id"
$install = Join-Path $test 'Installed'
$group = $id
$desktop = [Environment]::GetFolderPath('Desktop')
$shortcut = Join-Path $desktop "$id.lnk"
$registry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\${id}_is1"
New-Item -ItemType Directory $test | Out-Null
& $Iscc "/DPackageId=$id" "/DShortcutName=$id" "/O$test" installer/sapphire.iss
if ($LASTEXITCODE -ne 0) { throw 'Test installer compilation failed.' }
$setup = (Get-ChildItem $test -Filter '*setup.exe').FullName
$p = Start-Process -FilePath $setup -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR=`"$install`" /GROUP=`"$group`" /TASKS=desktopicon /LOG=`"$test/install.log`"" -WindowStyle Hidden -Wait -PassThru
if ($p.ExitCode -ne 0) { throw 'Installation failed.' }
foreach ($file in Get-ChildItem target/package -Recurse -File) {
    $relative = [IO.Path]::GetRelativePath((Join-Path $root 'target/package'), $file.FullName)
    if ((Get-FileHash $file.FullName).Hash -ne (Get-FileHash (Join-Path $install $relative)).Hash) { throw "Installed file mismatch $relative" }
}
if (-not (Test-Path $registry) -or -not (Test-Path $shortcut)) { throw 'Missing uninstall entry or desktop shortcut.' }
$menu = Join-Path ([Environment]::GetFolderPath('StartMenu')) "Programs/$group/Sapphire Migration Tool.lnk"
$shell = New-Object -ComObject WScript.Shell
if ($shell.CreateShortcut($menu).TargetPath -ne (Join-Path $install 'sapphire.exe')) { throw 'Start Menu shortcut mismatch.' }
$source = Join-Path $test 'Synthetic Source'
$archive = Join-Path $test 'Archive'
$restore = Join-Path $test 'Restored'
New-Item -ItemType Directory $source,$restore | Out-Null
[IO.File]::WriteAllText((Join-Path $source 'café-日本語.txt'), 'Disposable Sapphire packaging fixture')
& "$install/sapphire-cli.exe" backup $source $archive
if ($LASTEXITCODE -ne 0) { throw 'Packaged backup failed.' }
& "$install/sapphire-cli.exe" verify $archive
if ($LASTEXITCODE -ne 0) { throw 'Packaged verification failed.' }
& "$install/sapphire-cli.exe" restore $archive $restore --approve
if ($LASTEXITCODE -ne 0) { throw 'Packaged restore failed.' }
$original = Get-ChildItem $source -File
$restored = Get-ChildItem $restore -Recurse -File | Where-Object Name -eq $original.Name
if (-not $restored -or (Get-FileHash $original.FullName).Hash -ne (Get-FileHash $restored.FullName).Hash) { throw 'Restored hash mismatch.' }
$app = Start-Process -FilePath "$install/sapphire.exe" -PassThru
try {
    Start-Sleep -Seconds 5
    $app.Refresh()
    if ($app.HasExited -or $app.MainWindowHandle -eq 0) { throw 'Installed desktop startup failed.' }
    'Installed desktop created a window and remained running.'
} finally {
    if (-not $app.HasExited) { $app.Kill(); $app.WaitForExit() }
}
[IO.File]::WriteAllText((Join-Path $install 'preserve-user-file.txt'), 'preserve me')
$p = Start-Process -FilePath "$install/unins000.exe" -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -WindowStyle Hidden -Wait -PassThru
if ($p.ExitCode -ne 0) { throw 'Uninstall failed.' }
Start-Sleep -Seconds 2
if ((Test-Path "$install/sapphire.exe") -or (Test-Path $registry) -or (Test-Path $shortcut) -or (Test-Path $menu)) { throw 'Uninstall left registered application files.' }
if ((Get-Content "$install/preserve-user-file.txt" -Raw) -ne 'preserve me') { throw 'Uninstall modified user data.' }
'PASS - isolated directory and test AppId, installed hashes, shortcuts, HKCU uninstall entry, Unicode backup/restore, desktop startup, uninstall and unrelated-file preservation.'
