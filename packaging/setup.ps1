[CmdletBinding()]
param([switch]$Uninstall, [switch]$TestInstall)
$ErrorActionPreference = 'Stop'
if ($TestInstall) {
    $base = Join-Path $PSScriptRoot 'test-profile'
    $startup = Join-Path $base 'Startup'
    New-Item -ItemType Directory -Force -Path $startup | Out-Null
} else {
    $base = [Environment]::GetFolderPath('LocalApplicationData')
    $startup = [Environment]::GetFolderPath('Startup')
}
$dir = Join-Path $base 'Programs\LauncheR'
$exe = Join-Path $dir 'LauncheR.exe'
$link = Join-Path $startup 'LauncheR.lnk'
$legacyLink = Join-Path $startup 'GPUI Launcher.lnk'
$legacyExe = Join-Path $base 'Programs\GPUI Launcher\launcher.exe'
$shell = New-Object -ComObject WScript.Shell
if ((Test-Path -LiteralPath $link) -and $shell.CreateShortcut($link).TargetPath -ne $exe) {
    throw 'Another program owns the Startup shortcut. No changes were made.'
}
if (Get-Process LauncheR -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $legacyExe -or $_.Path -eq $exe -or $_.Path -eq (Join-Path $PSScriptRoot 'LauncheR.exe') }) {
    throw 'Choose Quit in the tray before running setup.'
}
if ($Uninstall) {
    foreach ($file in @($link, $exe, (Join-Path $dir 'GPUI-LICENSE'))) {
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
    if ((Test-Path -LiteralPath $dir) -and !(Get-ChildItem -LiteralPath $dir -Force)) { [IO.Directory]::Delete($dir) }
    Write-Output 'LauncheR and its Startup shortcut were removed.'
} else {
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'LauncheR.exe') -Destination $exe
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'GPUI-LICENSE') -Destination $dir
    $shortcut = $shell.CreateShortcut($link)
    $shortcut.TargetPath = $exe
    $shortcut.WorkingDirectory = $dir
    $shortcut.Save()
    if ($shell.CreateShortcut($link).TargetPath -ne $exe) { throw 'Startup shortcut verification failed.' }
    if ((Test-Path -LiteralPath $legacyLink) -and $shell.CreateShortcut($legacyLink).TargetPath -eq $legacyExe) {
        Remove-Item -LiteralPath $legacyLink
    }
    if (!$TestInstall) { Start-Process -FilePath $exe -WorkingDirectory $dir }
    Write-Output "LauncheR installed at $exe"
}


