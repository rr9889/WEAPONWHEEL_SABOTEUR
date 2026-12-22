# Weapon Wheel for The Saboteur (Steam package) - installer / uninstaller (Windows PowerShell 5.1+, no other requirements).
# Run through Install.bat / Uninstall.bat, or:  powershell -ExecutionPolicy Bypass -File WeaponWheel.ps1 install|uninstall|status [-Game "D:\Games\The Saboteur"]
# What it does: finds the game, backs up every file it will replace into <game>\_weaponwheel_backup\<time>\, copies the files from ..\game\,
# checks every copy against files.txt, and extracts the HUD icons from YOUR game's own packs (nothing from the game is shipped).
# Uninstall puts back exactly what was there before and removes only files it added that you have not changed since.
param([ValidateSet('install', 'uninstall', 'status', 'icons')][string]$Action = 'install', [string]$Game = '', [switch]$NoPause)
$ErrorActionPreference = 'Stop'
$Here = Split-Path -Parent $MyInvocation.MyCommand.Path
$Pkg = Split-Path -Parent $Here
$Payload = Join-Path $Pkg 'game'
$Tools = Join-Path $Here 'tools'
$Mod = 'Weapon Wheel'

function Say([string]$m, [string]$c = 'Gray') { Write-Host $m -ForegroundColor $c }
function Digest([string]$f) { (Get-FileHash -LiteralPath $f -Algorithm SHA256).Hash.ToLower() }
function Test-Game([string]$d) { $d -and (Test-Path -LiteralPath (Join-Path $d 'Saboteur.exe')) }

function Get-SteamLibraries {
    # Steam install folder from the registry, plus every library listed in steamapps\libraryfolders.vdf
    $roots = New-Object System.Collections.Generic.List[string]
    $p = (Get-ItemProperty 'HKCU:\SOFTWARE\Valve\Steam' -ErrorAction SilentlyContinue).SteamPath; if ($p) { $roots.Add(($p -replace '/', '\')) }
    foreach ($k in 'HKLM:\SOFTWARE\WOW6432Node\Valve\Steam', 'HKLM:\SOFTWARE\Valve\Steam') {
        $p = (Get-ItemProperty $k -ErrorAction SilentlyContinue).InstallPath; if ($p) { $roots.Add($p) }
    }
    $roots.Add('C:\Program Files (x86)\Steam')
    $libs = New-Object System.Collections.Generic.List[string]
    foreach ($r in $roots) {
        $libs.Add($r)
        $vdf = Join-Path $r 'steamapps\libraryfolders.vdf'
        if (Test-Path -LiteralPath $vdf) {
            foreach ($m in [regex]::Matches((Get-Content -LiteralPath $vdf -Raw), '"path"\s+"([^"]+)"')) { $libs.Add(($m.Groups[1].Value -replace '\\\\', '\')) }
        }
    }
    $libs | Select-Object -Unique
}

function Find-Game {
    $c = New-Object System.Collections.Generic.List[string]
    # Steam first: this is the Steam package. Use -Game "<folder>" to pick another copy.
    $u = (Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Steam App 24880' -ErrorAction SilentlyContinue).InstallLocation
    if ($u) { $c.Add($u) }
    foreach ($l in Get-SteamLibraries) { $c.Add((Join-Path $l 'steamapps\common\The Saboteur')) }
    foreach ($k in 'HKLM:\SOFTWARE\WOW6432Node\GOG.com\Games\*', 'HKLM:\SOFTWARE\GOG.com\Games\*') {
        Get-ItemProperty $k -ErrorAction SilentlyContinue | Where-Object { $_.gameName -like 'The Saboteur*' -and $_.path } | ForEach-Object { $c.Add($_.path) }
    }
    foreach ($k in 'HKLM:\SOFTWARE\WOW6432Node\EA Games\The Saboteur', 'HKLM:\SOFTWARE\EA Games\The Saboteur') {
        $p = (Get-ItemProperty $k -ErrorAction SilentlyContinue).'Install Dir'; if ($p) { $c.Add($p) }
    }
    foreach ($d in 'C:\GOG Games\The Saboteur', 'C:\Program Files (x86)\GOG Galaxy\Games\The Saboteur', 'C:\Saboteur\The Saboteur',
        'C:\Program Files (x86)\EA Games\The Saboteur', 'C:\Program Files (x86)\Origin Games\The Saboteur') { $c.Add($d) }
    foreach ($d in $c) { if (Test-Game $d) { return (Resolve-Path -LiteralPath $d).Path } }
    return $null
}

function Pick-Game {
    Add-Type -AssemblyName System.Windows.Forms
    $f = New-Object System.Windows.Forms.FolderBrowserDialog
    $f.Description = 'Select The Saboteur folder (the one that contains Saboteur.exe)'
    if ($f.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { return $f.SelectedPath }
    return $null
}

function Get-Sections([string]$exe) {
    $b = [IO.File]::ReadAllBytes($exe)
    $pe = [BitConverter]::ToInt32($b, 0x3C); $n = [BitConverter]::ToUInt16($b, $pe + 6); $osz = [BitConverter]::ToUInt16($b, $pe + 20)
    $o = $pe + 24 + $osz
    for ($i = 0; $i -lt $n; $i++) { [Text.Encoding]::ASCII.GetString($b, $o + $i * 40, 8).TrimEnd([char]0) }
}

function Read-List { Get-Content -LiteralPath (Join-Path $Here 'files.txt') | Where-Object { $_ -and -not $_.StartsWith('#') } | ForEach-Object { $p = $_ -split "`t"; [pscustomobject]@{ Path = $p[0]; Sha = $p[1] } } }

function Get-Icons {
    @('dialog_paper_AB', 'shr_ammo_underscoreink_AB', 'shr_icon_rdx_explosive_AB', 'shr_icon_rdx_detonator_AB', 'shr_icon_short_fuse_AB', 'shr_icon_long_fuse_AB') +
    (@('mp40', 'mp44', 'mp60', 'sten', 'thompson', 'thompson_mag', 'shotgun', 'sawed-off', 'shotgunhunter', 'shotgun_terrorsquad', 'mauser', 'walther_silencer',
            'waltherppk', 'luger', 'dierker', 'magnum', 'hunting_rifle', 'gewher', 'karbine', 'flamethrower', 'panzershrek', 'bazooka', 'grenade', 'molotov',
            'smoke_grenade') | ForEach-Object { "shr_weapon_$($_)_AB" })
}

function Extract-Icons([string]$g) {
    # The wheel draws the game's own HUD icons. They are copied out of the installed packs (read-only) into scripts\MoreSlots\.
    $ErrorActionPreference = 'Continue'   # the pack tools report progress on stderr; that is not a failure (exit codes are checked)
    $out = Join-Path $g 'scripts\MoreSlots'
    New-Item -ItemType Directory -Force $out | Out-Null
    $missing = @(Get-Icons | Where-Object { -not (Test-Path -LiteralPath (Join-Path $out "$_.dds")) })
    $made = @()
    if (-not $missing.Count) { return $made }
    if (-not (Test-Path (Join-Path $Tools 'sab_pack.exe'))) { Say '  icon tools missing: the wheel uses its built-in symbols instead' Yellow; return $made }
    $tmp = Join-Path $env:TEMP ("weaponwheel_icons_" + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force $tmp | Out-Null
    try {
        # GOG patch packs first; Steam has no patch packs, its icons are in the base Global\Dynamic0.megapack (same sub-pack key)
        foreach ($src in @(@('Global\patchdynamic0.megapack', 'crc:0xC5FFB73B'), @('France\patchmega.megapack', '#0'), @('Global\Dynamic0.megapack', 'crc:0xC5FFB73B'))) {
            if (-not $missing.Count) { break }
            $pack = Join-Path $g $src[0]
            if (-not (Test-Path -LiteralPath $pack)) { continue }
            $sub = Join-Path $tmp 'hud.sub'
            & (Join-Path $Tools 'sab_pack.exe') extract $pack $src[1] $sub 2>$null | Out-Null
            if ($LASTEXITCODE -ne 0) { continue }
            $listing = (& (Join-Path $Tools 'sab_dtex.exe') list $sub 2>$null) | Out-String
            $names = @([regex]::Matches($listing, '"([^"]+)"') | ForEach-Object { $_.Groups[1].Value })
            foreach ($n in @($missing | Where-Object { $names -contains $_ })) {
                $dt = Join-Path $tmp "$n.dtex"
                & (Join-Path $Tools 'sab_dtex.exe') carve $sub $n $dt 2>$null | Out-Null
                if ($LASTEXITCODE -ne 0) { continue }
                & (Join-Path $Tools 'sab_dtex.exe') extract $dt (Join-Path $out "$n.dds") 2>$null | Out-Null
                if ($LASTEXITCODE -eq 0) { $made += "scripts\MoreSlots\$n.dds" }
            }
            $missing = @($missing | Where-Object { $made -notcontains "scripts\MoreSlots\$_.dds" })
        }
    } finally { Remove-Item -Recurse -Force -LiteralPath $tmp -ErrorAction SilentlyContinue }
    if ($missing.Count) { Say "  $($missing.Count) icon(s) not found in this game's packs: the wheel draws a plain symbol for those" Yellow }
    return $made
}

function Install([string]$g) {
    $exe = Join-Path $g 'Saboteur.exe'
    if ((Get-Sections $exe) -contains '.bind') {
        throw 'This Saboteur.exe is wrapped with Steam DRM (.bind section), so the plugin cannot check or patch it. The current Steam release is not wrapped; verify the game files in Steam and try again.'
    }
    $loaders = @('dinput8.dll', 'winmm.dll', 'version.dll', 'dsound.dll', 'xinput1_3.dll') | Where-Object { Test-Path -LiteralPath (Join-Path $g $_) }
    $steamStock = (Digest $exe) -eq 'c0af25eadc46afa209d2c0cbc2bd6bdfcaf0a9d1c760d56fa0b65928aa563900'
    $sabse = Test-Path -LiteralPath (Join-Path $g 'scripts\SABSE.asi')
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $root = Join-Path $g '_weaponwheel_backup'
    $bk = Join-Path $root $stamp
    $receipt = New-Object System.Collections.Generic.List[string]
    # the bundled ASI loader (dinput8.dll) is installed only when the game has no loader yet
    $list = @(Read-List | Where-Object { ($sabse -or -not $_.Path.StartsWith('SABSE\')) -and (-not $loaders -or $_.Path -ne 'dinput8.dll') })
    New-Item -ItemType Directory -Force $bk | Out-Null
    foreach ($f in $list) {                                    # 1. back up everything first
        $dst = Join-Path $g $f.Path
        if (Test-Path -LiteralPath $dst) {
            $to = Join-Path $bk $f.Path
            New-Item -ItemType Directory -Force (Split-Path -Parent $to) | Out-Null
            Copy-Item -LiteralPath $dst -Destination $to -Force
            if ((Digest $to) -ne (Digest $dst)) { throw "Backup of $($f.Path) could not be verified; nothing was changed." }
        }
    }
    $done = @()
    try {                                                      # 2. copy and verify
        foreach ($f in $list) {
            $dst = Join-Path $g $f.Path
            $was = Test-Path -LiteralPath $dst
            New-Item -ItemType Directory -Force (Split-Path -Parent $dst) | Out-Null
            Copy-Item -LiteralPath (Join-Path $Payload $f.Path) -Destination $dst -Force
            if ((Digest $dst) -ne $f.Sha) { throw "$($f.Path) did not copy correctly." }
            $done += $f
            $receipt.Add(("{0}`t{1}`t{2}" -f $f.Path, $(if ($was) { 'replaced' } else { 'added' }), $f.Sha))
        }
    } catch {
        Say "  copying failed, restoring the previous files..." Yellow
        foreach ($f in $done) {                                # put back what was there
            $dst = Join-Path $g $f.Path; $from = Join-Path $bk $f.Path
            if (Test-Path -LiteralPath $from) { Copy-Item -LiteralPath $from -Destination $dst -Force } else { Remove-Item -LiteralPath $dst -Force }
        }
        throw
    }
    $ini = Join-Path $g 'scripts\MoreSlots.ini'
    if (-not $sabse) {                                         # the dagger needs SABSE: switch it off rather than leave a dead option on
        (Get-Content -LiteralPath $ini) -replace '^WheelDagger=1', 'WheelDagger=0' | Set-Content -LiteralPath $ini -Encoding Ascii
        $i = $receipt.FindIndex({ param($l) $l.StartsWith("scripts\MoreSlots.ini`t") })
        $p = $receipt[$i] -split "`t"; $receipt[$i] = ("{0}`t{1}`t{2}" -f $p[0], $p[1], (Digest $ini))
    }
    $rfile = Join-Path $bk 'receipt.txt'
    $receipt | Set-Content -LiteralPath $rfile -Encoding UTF8          # the receipt exists before anything optional runs
    $stamp | Set-Content -LiteralPath (Join-Path $root 'latest.txt') -Encoding Ascii
    try {                                                              # icons are optional: a failure here never undoes the install
        foreach ($n in (Extract-Icons $g)) { Add-Content -LiteralPath $rfile -Value ("{0}`t{1}`t{2}" -f $n, 'added', (Digest (Join-Path $g $n))) -Encoding UTF8 }
    } catch { Say "  HUD icons were not copied ($($_.Exception.Message)); the wheel uses simple symbols. Install-Icons.bat retries." Yellow }
    Say ''
    Say "$Mod installed into $g" Green
    Say "  Backup of the files it replaced: $bk"
    if (-not $loaders) { Say '  No ASI loader was found, so the bundled one was added (dinput8.dll = Ultimate ASI Loader 9.7.4, MIT).' }
    if ($steamStock -and -not (Test-Path -LiteralPath (Join-Path $g 'scripts\SaboteurSkipIntro.asi'))) {
        Say '  NOTE: the unmodified Steam game can crash at start-up on CPUs with many threads (seen with 16), with or without' Yellow
        Say '        this mod. SKIPINTRO_SABOTEUR 1.2.2 fixes that in memory (HighCoreFix). Install it if the game will not start.' Yellow
    }
    if (-not $sabse) { Say '  SABSE is not installed, so the dagger is switched off (WheelDagger=0). The wheel itself works without it.' Yellow }
    Say '  In game: hold Q, aim with the mouse, release to equip.'
}

function Uninstall([string]$g) {
    $root = Join-Path $g '_weaponwheel_backup'
    $latest = Join-Path $root 'latest.txt'
    if (-not (Test-Path -LiteralPath $latest)) { throw "No Weapon Wheel install by this installer was found in $g (nothing to undo)." }
    $stamp = (Get-Content -LiteralPath $latest -First 1).Trim()
    $bk = Join-Path $root $stamp
    $kept = @(); $loaderKept = $false
    foreach ($line in Get-Content -LiteralPath (Join-Path $bk 'receipt.txt')) {
        $p = $line -split "`t"; $rel = $p[0]; $how = $p[1]; $sha = $p[2]
        $dst = Join-Path $g $rel
        $changed = (Test-Path -LiteralPath $dst) -and ((Digest $dst) -ne $sha)
        if ($changed) { $kept += $rel; continue }                # you changed it after installing: leave yours alone
        if ($rel -eq 'dinput8.dll' -and @(Get-ChildItem -LiteralPath (Join-Path $g 'scripts') -Filter *.asi -ErrorAction SilentlyContinue | Where-Object { $_.Name -ne 'MoreSlots.asi' }).Count) {
            $loaderKept = $true; continue
        }
        if ($how -eq 'replaced') {
            Copy-Item -LiteralPath (Join-Path $bk $rel) -Destination $dst -Force
        } elseif (Test-Path -LiteralPath $dst) {
            Remove-Item -LiteralPath $dst -Force
        }
    }
    foreach ($d in 'SABSE\mods\weaponwheel', 'SABSE\mods', 'SABSE', 'scripts\MoreSlots') {   # only folders left empty
        $full = Join-Path $g $d
        if ((Test-Path -LiteralPath $full) -and -not (Get-ChildItem -LiteralPath $full -Force)) { Remove-Item -LiteralPath $full -Force }
    }
    Rename-Item -LiteralPath $latest -NewName "uninstalled-$stamp.txt"
    Say ''
    Say "$Mod removed: the files it replaced are back." Green
    foreach ($k in $kept) { Say "  kept $k (changed after install; the original is in $bk)" Yellow }
    if ($loaderKept) { Say '  kept dinput8.dll (the ASI loader this mod added): other ASI mods in scripts\ still need it' Yellow }
}

try {
    if (-not $Game) { $Game = Find-Game }
    if (-not (Test-Game $Game)) { Say 'The Saboteur was not found automatically.' Yellow; $Game = Pick-Game }
    if (-not (Test-Game $Game)) { throw 'No game folder selected (it must contain Saboteur.exe).' }
    Say "Game folder: $Game"
    if ($Action -eq 'status') {
        $latest = Join-Path $Game '_weaponwheel_backup\latest.txt'
        if (Test-Path -LiteralPath $latest) { Say "Installed by this installer ($(Get-Content -LiteralPath $latest -First 1))" Green } else { Say 'Not installed by this installer.' }
    } else {
        if (Get-Process -Name Saboteur -ErrorAction SilentlyContinue) { throw 'Close The Saboteur first.' }
        if ($Action -eq 'icons') {   # only the HUD icons (e.g. after installing the mod with the Saboteur Mod Manager)
            $made = @(Extract-Icons $Game)
            Say "Copied $($made.Count) HUD icon(s) from your game's packs into scripts\MoreSlots (already there: skipped)." Green
            Say 'To remove them later, delete the scripts\MoreSlots folder.'
        } elseif ($Action -eq 'install') {
            if (Test-Path -LiteralPath (Join-Path $Game '_weaponwheel_backup\latest.txt')) { Say 'Already installed: removing that install first, so the backup stays your original files.'; Uninstall $Game }
            Install $Game
        } else { Uninstall $Game }
    }
    $code = 0
} catch {
    Say ''
    Say "Stopped: $($_.Exception.Message)" Red
    $code = 1
}
if (-not $NoPause) { Write-Host ''; Read-Host 'Press Enter to close' | Out-Null }
exit $code
