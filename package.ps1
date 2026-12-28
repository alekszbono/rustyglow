# Makes dist\rustyglow-<version>-x64.zip and its SHA-256 from a finished release build.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$sums = @{
    'PawnIO_setup.exe' = '1f519a22e47187f70a1379a48ca604981c4fcf694f4e65b734aaa74a9fba3032'
    'SmbusPIIX4.bin'   = '91f9b4b1c39e3d399ce48477a89d8f6bd3e58a2241064a4daec3a1513dff56e5'
    'SmbusI801.bin'    = 'a0f7d066e7efda28c0e754c1f52dbd8dc280d388ba8575b514a80cb67490530c'
}
foreach ($f in $sums.Keys) {
    if ((Get-FileHash "vendor\pawnio\$f" -Algorithm SHA256).Hash -ne $sums[$f]) { throw "$f is not the published file" }
}
$v = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$pack = "dist\rustyglow-$v"
New-Item -ItemType Directory -Force "$pack\licenses" | Out-Null
Copy-Item target\release\rustyglow.exe, target\release\rustyglow-ram.exe, LICENSE, README.md, THIRD-PARTY.md $pack -Force
Copy-Item licenses\*, vendor\pawnio\GPL-2.0.txt, vendor\pawnio\LGPL-2.1.txt "$pack\licenses" -Force
$zip = "dist\rustyglow-$v-x64.zip"
Compress-Archive -Path "$pack\*" -DestinationPath $zip -Force
(Get-FileHash $zip -Algorithm SHA256).Hash.ToLower() + "  rustyglow-$v-x64.zip" | Out-File -Encoding ascii "$zip.sha256"
Get-Item $zip | Select-Object FullName, Length
