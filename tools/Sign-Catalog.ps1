# Run locally with PowerShell 7. The private key never goes into the catalog.
[CmdletBinding()]
param([switch]$Initialize)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$protectedDir = Join-Path $root '.signing'
$keyFile = Join-Path $protectedDir 'catalog.dpapi'
$catalog = Join-Path $root 'catalog'
$public = Join-Path $catalog 'public-key.hex'
$scope = [Security.Cryptography.DataProtectionScope]::CurrentUser
$signer = [Security.Cryptography.ECDsa]::Create([Security.Cryptography.ECCurve+NamedCurves]::nistP256)
try {
    if ($Initialize) {
        if ((Test-Path $keyFile) -or (Test-Path $public)) { throw 'Signing identity already exists.' }
        New-Item -ItemType Directory -Force $protectedDir | Out-Null
        $sealed = [Security.Cryptography.ProtectedData]::Protect($signer.ExportPkcs8PrivateKey(),$null,$scope)
        [IO.File]::WriteAllBytes($keyFile,$sealed)
    }
    $bytes = [Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($keyFile),$null,$scope)
    $consumed = 0
    $signer.ImportPkcs8PrivateKey($bytes,[ref]$consumed)
    [Array]::Clear($bytes,0,$bytes.Length)
    $point = $signer.ExportParameters($false).Q
    $hex = [Convert]::ToHexString([byte[]](@(4) + $point.X + $point.Y))
    if ($Initialize) { [IO.File]::WriteAllText($public,$hex) }
    if ($hex -cne [IO.File]::ReadAllText($public).Trim()) { throw 'Signing key mismatch.' }
    $source = Get-Content -LiteralPath "$catalog/source.json" -Raw | ConvertFrom-Json
    $seen = @{}
    foreach ($item in $source.plugins) {
        if ($item.name -cnotmatch '^[A-Za-z0-9-]{1,48}$' -or $seen.ContainsKey($item.name)) { throw 'Invalid or duplicate plugin name.' }
        $seen[$item.name] = $true
        foreach ($v in $item.version,$item.min_launcher,$item.min_app) {
            if ($v -notmatch '^\d+\.\d+\.\d+$') { throw 'Invalid version.' }
        }
        $path = Join-Path $catalog ($item.name + '.json')
        $manifest = Get-Content -Raw -LiteralPath $path | ConvertFrom-Json
        if ($item.name -cne $manifest.name -or !$manifest.tabs) { throw 'Invalid manifest.' }
        $item | Add-Member sha256 (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
    }
    $payload = ConvertTo-Json -InputObject $source -Depth 12 -Compress
    $signature = $signer.SignData([Text.Encoding]::UTF8.GetBytes($payload),[Security.Cryptography.HashAlgorithmName]::SHA256,[Security.Cryptography.DSASignatureFormat]::IeeeP1363FixedFieldConcatenation)
    $envelope = @{payload=$payload; signature=[Convert]::ToHexString($signature)} | ConvertTo-Json -Compress
    [IO.File]::WriteAllText("$catalog/catalog.json",$envelope)
} finally { $signer.Dispose() }
