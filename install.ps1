param([ValidateSet("install","restore","status","build")]$Action="status",[string]$Game="C:\Saboteur\The Saboteur")
$ErrorActionPreference="Stop"
Set-Location $PSScriptRoot
$live=Join-Path $Game "scripts"
$mod=Join-Path $Game "SABSE\mods\weaponwheel"
$asi=Join-Path $live 'MoreSlots.asi'
$ini=Join-Path $live 'MoreSlots.ini'
function Get-Digest($file){(Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash}
if($Action -eq 'build'){
    cargo build --release
    if($LASTEXITCODE){throw 'Build failed'}
    New-Item -ItemType Directory -Force release | Out-Null
    Copy-Item target\i686-pc-windows-msvc\release\moreslots.dll release\MoreSlots.asi
    Get-Digest release\MoreSlots.asi
    return
}
if($Action -eq 'status'){
    Get-FileHash -LiteralPath $asi,$ini
    Get-Content $ini | Select-String '^(Wheel|ExtraGunSlots|Melee=)'
    return
}
if(Get-Process Saboteur -ErrorAction SilentlyContinue){throw 'Close The Saboteur first'}
$base='FF8E54F863429F5A911E939693531774CC5326ABF30B301C4254C35A8A5CF36F'
$old=Get-Digest $asi
if($old -ne $base -and (!(Test-Path rollback\installed.txt) -or $old -ne (Get-Content rollback\installed.txt -First 1))){throw 'Unknown MoreSlots build, left unchanged'}
if($Action -eq 'install'){
    if(!(Test-Path "$Game\scripts\SABSE.asi") -or !(Test-Path "$live\MoreSlots")){throw 'Install SABSE and MoreSlots 0.8 with HUD art first'}
    $hash=Get-Digest release\MoreSlots.asi
    if($old -eq $base){
        if(Test-Path $mod){throw 'Existing unrelated companion found'}
        New-Item -ItemType Directory -Force rollback | Out-Null
        Copy-Item -LiteralPath $asi,$ini -Destination rollback
    }
    if((Get-Digest rollback\MoreSlots.asi) -ne $base){throw 'Missing original plugin'}
    New-Item -ItemType Directory -Force $mod | Out-Null
    & "$PSScriptRoot\tools\art.ps1" $Game $live
    Copy-Item dagger\*.lua $mod
    if(!(Select-String -Path $ini -Pattern '^WheelKey=' -Quiet)){
        $config=(Get-Content $ini -Raw) -replace '(?m)^ExtraGunSlots=\d+','ExtraGunSlots=14'
        Set-Content -LiteralPath $ini -Value $config -Encoding Ascii
        Get-Content Wheel.ini | Add-Content -LiteralPath $ini -Encoding Ascii
    }
    Copy-Item release\MoreSlots.asi $asi -Force
    if((Get-Digest $asi) -ne $hash){throw 'Install failed verification'}
    $hash | Set-Content rollback\installed.txt
    Write-Output "Installed $hash"
}else{
    if($old -eq $base){return}
    if((Get-Digest rollback\MoreSlots.asi) -ne $base){throw 'Backup verification failed'}
    Copy-Item -LiteralPath $ini -Destination rollback\Wheel.ini
    Copy-Item rollback\MoreSlots.asi,rollback\MoreSlots.ini $live -Force
    foreach($f in 'main.lua','manifest.lua'){
        if(Test-Path "$mod\$f"){Remove-Item -LiteralPath "$mod\$f"}
    }
    if((Test-Path $mod) -and !(Get-ChildItem -LiteralPath $mod -Force)){Remove-Item -LiteralPath $mod}
    if(Test-Path rollback\icons.txt){
        foreach($n in Get-Content rollback\icons.txt){
            if($n -match '^shr_icon_[a-z_]+_AB$' -and (Test-Path "$live\MoreSlots\$n.dds") -and (Test-Path "target\localart\$n.dds") -and (Get-Digest "$live\MoreSlots\$n.dds") -eq (Get-Digest "target\localart\$n.dds")){Remove-Item -LiteralPath "$live\MoreSlots\$n.dds"}
        }
    }
    Write-Output 'Restored original MoreSlots plugin and configuration'
}

