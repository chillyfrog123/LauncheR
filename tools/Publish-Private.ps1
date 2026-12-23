# Run in PowerShell 7 from a maintainer checkout with GitHub CLI access.
[CmdletBinding()]
param([switch]$VerifyOnly)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot
$repo='chillyfrog123/LauncheR-Plugins'
$out="$root/dist/store"
$src="$root/catalog"
$allow=@('README.md','CONTRIBUTING.md','source.json','catalog.json','TaskE.json','public-key.hex','verify.mjs','.gitattributes','.github/PULL_REQUEST_TEMPLATE.md','.github/workflows/check.yml')
$packages=[ordered]@{
    'TaskE-v1.0.0'=@('TaskE.json','TaskE-plugin-1.0.0.zip')
    'TaskE-0.6.2'=@('TaskE-0.6.2-win-x64.zip')
    'LauncheR-0.2.0'=@('LauncheR-0.2.0-win-x64.zip','SHA256SUMS.txt')
}
function Assert-ToolSuccess([string]$operation){if ($LASTEXITCODE -ne 0){throw "$operation failed. No further changes attempted."}}
node "$src/verify.mjs"
Assert-ToolSuccess 'Catalog verification'
foreach($file in $allow){Get-Item -LiteralPath "$src/$file" | Out-Null}
$checks=Get-Content -LiteralPath "$out/SHA256SUMS.txt"
foreach($name in $packages.Values){
    foreach($asset in $name){
        if($asset -eq 'SHA256SUMS.txt'){continue}
        $hash=(Get-FileHash -LiteralPath "$out/$asset" -Algorithm SHA256).Hash
        if("$hash  $asset" -notin $checks){throw "Hash mismatch for $asset"}
    }
}
if((Get-FileHash "$src/TaskE.json").Hash -ne (Get-FileHash "$out/TaskE.json").Hash){throw 'Repackage the signed manifest.'}
if($VerifyOnly){Write-Output 'Private release inputs verified.';return}
$login=gh api user --jq .login
Assert-ToolSuccess 'GitHub authentication'
if($login -ne 'chillyfrog123'){throw 'Select the repository owner account.'}
$visibility=gh repo view $repo --json visibility --jq .visibility 2>$null
if($LASTEXITCODE){
    gh repo create $repo --private --description 'Optional LauncheR integrations and standalone Windows downloads'
    Assert-ToolSuccess 'Private repository creation'
    $visibility=gh repo view $repo --json visibility --jq .visibility
    Assert-ToolSuccess 'Visibility check'
}
if($visibility -ne 'PRIVATE'){throw 'This command can publish only to the private catalog.'}
$work=Join-Path $root ('target/catalog-release-'+[guid]::NewGuid().ToString('N'))
gh repo clone $repo $work
Assert-ToolSuccess 'Clone'
$branch=git -C $work branch --show-current
if($branch -ne 'main'){
    if(git -C $work branch --list){throw 'Unexpected default branch.'}
    git -C $work switch --orphan main
    Assert-ToolSuccess 'Initialize main'
}
if(Test-Path "$work/catalog.json"){
    $old=Get-Content "$work/catalog.json" -Raw | ConvertFrom-Json
    $new=Get-Content "$src/catalog.json" -Raw | ConvertFrom-Json
    if($old.payload -cne $new.payload -and ($old.payload|ConvertFrom-Json).revision -ge ($new.payload|ConvertFrom-Json).revision){throw 'Increment the signed revision before publishing.'}
}
foreach($file in $allow){
    $dest=Join-Path $work $file
    New-Item -ItemType Directory -Force (Split-Path $dest) | Out-Null
    Copy-Item -LiteralPath "$src/$file" -Destination $dest
}
git -C $work add -- $allow
Assert-ToolSuccess 'Stage catalog'
git -C $work diff --cached --quiet
if($LASTEXITCODE -eq 1){
    git -C $work commit -m 'Ship the verified LauncheR plugin catalog'
    Assert-ToolSuccess 'Catalog commit'
    git -C $work push origin HEAD:main
    Assert-ToolSuccess 'Publish catalog'
}else{Assert-ToolSuccess 'Review index'}
foreach($tag in $packages.Keys){
    $paths=@($packages[$tag] | ForEach-Object {Join-Path $out $_})
    $release=gh release view $tag --repo $repo --json tagName --jq .tagName 2>$null
    if($LASTEXITCODE){
        $pin=if($tag -like 'LauncheR-*'){'--latest'}else{'--latest=false'}
        gh release create $tag --repo $repo --target main --title $tag --notes 'Standalone Windows download. See README for compatibility and setup.' $pin @paths
        Assert-ToolSuccess "Create $tag"
    }
    $verify=New-Item -ItemType Directory -Force "$work/check-$tag"
    gh release download $tag --repo $repo --dir $verify
    Assert-ToolSuccess "Download $tag"
    foreach($path in $paths){
        $download=Join-Path $verify (Split-Path $path -Leaf)
        if((Get-FileHash -LiteralPath $path).Hash -ne (Get-FileHash -LiteralPath $download).Hash){throw "Existing release differs from $path. Use a new version."}
    }
    Write-Output "Verified $tag"
}
