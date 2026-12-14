$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
$version=(Get-Content Cargo.toml|Select-String '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
if(!$version){throw 'Missing version'}
$package="Sova-Update-$version-x64.zip"
Compress-Archive -LiteralPath target/release/sova.exe -DestinationPath $package -Force
Get-FileHash -LiteralPath $package
