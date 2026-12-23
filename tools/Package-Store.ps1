[CmdletBinding()]
param([Parameter(Mandatory)][string]$TaskEExe)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot
$launcher=Get-Item -LiteralPath "$root/target/release/LauncheR.exe"
$task=Get-Item -LiteralPath $TaskEExe
if($task.Name -cne 'TaskE.exe' -or $task.VersionInfo.FileVersion -ne '0.6.3' -or $launcher.VersionInfo.FileVersion -ne '0.2.0'){throw 'Check the release versions.'}
node "$root/catalog/verify.mjs"
if($LASTEXITCODE){throw 'Invalid catalog.'}
$out=New-Item -ItemType Directory -Force "$root/dist/store"
$files=@{
    'LauncheR-0.2.0-win-x64.zip'=@($launcher.FullName,"$root/GPUI-LICENSE","$root/packaging/setup.ps1","$root/packaging/Install.cmd","$root/packaging/Uninstall.cmd","$root/docs/usage.md")
    'TaskE-0.6.3-win-x64.zip'=@($task.FullName,"$root/GPUI-LICENSE")
    'TaskE-plugin-1.0.0.zip'=@("$root/catalog/catalog.json","$root/catalog/TaskE.json","$root/catalog/README.md")
}
foreach($entry in $files.GetEnumerator()){
    Compress-Archive -LiteralPath $entry.Value -DestinationPath "$out/$($entry.Key)" -Force
}
Copy-Item -LiteralPath "$root/catalog/TaskE.json" -Destination $out
$names=@($files.Keys)+'TaskE.json'
$lines=foreach($name in $names){$hash=(Get-FileHash -LiteralPath "$out/$name" -Algorithm SHA256).Hash; "$hash  $name"}
$lines | Set-Content -LiteralPath "$out/SHA256SUMS.txt" -Encoding ascii
