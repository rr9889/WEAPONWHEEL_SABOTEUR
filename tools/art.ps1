param($Game,$Live)
$tools='C:\Users\Admin\src\saboteur-tools-0.4.0\bin\saboteur-modding-tools-0.4.0-win64'
$hud=Join-Path $Live 'MoreSlots'
$names=@('shr_icon_rdx_explosive_AB','shr_icon_rdx_detonator_AB','shr_icon_short_fuse_AB','shr_icon_long_fuse_AB')
$missing=@($names | Where-Object {!(Test-Path "$hud\$_.dds")})
if(!$missing.Count){return}
if(!(Test-Path "$tools\sab_pack.exe")){Write-Warning "Using built-in wheel symbols for missing HUD textures";return}
$cache=Join-Path $PSScriptRoot '..\target\localart'
New-Item -ItemType Directory -Force $cache | Out-Null
& "$tools\sab_pack.exe" extract "$Game\Global\patchdynamic0.megapack" crc:0xC5FFB73B "$cache\hud.sub"
if($LASTEXITCODE){throw "Unable to read local HUD"}
foreach($n in $missing){
    & "$tools\sab_dtex.exe" carve "$cache\hud.sub" $n "$cache\$n.dtex"
    if($LASTEXITCODE){throw "HUD entry missing $n"}
    & "$tools\sab_dtex.exe" extract "$cache\$n.dtex" "$cache\$n.dds"
    if($LASTEXITCODE){throw "Unable to read $n"}
    Copy-Item "$cache\$n.dds" $hud
    $n | Add-Content "$PSScriptRoot\..\rollback\icons.txt"
}
