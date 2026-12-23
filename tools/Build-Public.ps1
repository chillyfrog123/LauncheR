# Build and test a standalone release without embedding the builder's profile path.
[CmdletBinding()]
param([switch]$Offline, [string]$OutputDir = 'dist/public')
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
$oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $profileDir = [IO.Path]::GetFullPath($env:USERPROFILE).TrimEnd('\')
    $prefixes = @($profileDir, $profileDir.Replace('\','/')) | Select-Object -Unique
    $flags = @($prefixes | ForEach-Object { "--remap-path-prefix=$_=/build/user" })
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    [string[]]$offlineArgs = @(); if ($Offline) { $offlineArgs += '--offline' }
    cargo test --release --locked @offlineArgs
    if ($LASTEXITCODE) { throw 'Tests failed.' }
    cargo build --release --locked @offlineArgs
    if ($LASTEXITCODE) { throw 'Build failed.' }
    $exe = Get-Item -LiteralPath 'target/release/LauncheR.exe'
    $bytes = [IO.File]::ReadAllBytes($exe.FullName)
    foreach ($encoding in [Text.Encoding]::ASCII,[Text.Encoding]::Unicode) {
        $content = $encoding.GetString($bytes)
        foreach ($prefix in $prefixes) {
            if ($content.IndexOf($prefix,[StringComparison]::OrdinalIgnoreCase) -ge 0) {
                throw 'Private build path remains in the binary. Do not publish.'
            }
        }
    }
    node catalog/verify.mjs
    if ($LASTEXITCODE) { throw 'Plugin catalog verification failed.' }
    $version = $exe.VersionInfo.FileVersion
    $out = New-Item -ItemType Directory -Force $OutputDir
    $archive = Join-Path $out "LauncheR-$version-win-x64.zip"
    Compress-Archive -LiteralPath @($exe.FullName,'GPUI-LICENSE','packaging/setup.ps1','packaging/Install.cmd','packaging/Uninstall.cmd','docs/usage.md') -DestinationPath $archive -Force
    $hash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash
    "$hash  $([IO.Path]::GetFileName($archive))" | Set-Content -LiteralPath (Join-Path $out 'SHA256SUMS.txt') -Encoding ascii
    Write-Output "Verified package: $archive"
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
    Pop-Location
}
