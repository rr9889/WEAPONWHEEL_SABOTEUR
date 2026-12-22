WEAPON WHEEL for The Saboteur (STEAM PC) - version {version}
https://github.com/rr9889/WEAPONWHEEL_SABOTEUR

Hold Q, aim with the mouse (or tap the arrow keys), release to equip. Scroll or Page Up / Page Down for more pages.
Up to 16 guns plus explosives and throwables; with SABSE installed, a dagger with right-click swings and E takedowns.

REQUIREMENTS
  - The Saboteur, Steam version (current Steam release, Saboteur.exe SHA-256 c0af25ea...563900). The game code the
    plugin uses is byte-identical to the GOG version, which this package also supports.
  - An ASI loader. Included: dinput8.dll = Ultimate ASI Loader 9.7.4 (x86, MIT licence, LICENSE-UltimateASILoader.txt).
    The installer adds it only if your game folder has no loader yet.
  - Steam players with many-thread CPUs: the unmodified Steam game can crash at start-up (seen with 16 threads),
    with or without this mod. SKIPINTRO_SABOTEUR 1.2.2 fixes that in memory (HighCoreFix=1).
  - Optional: SABSE (script extender) for the dagger. Without it the wheel works and the dagger is switched off.

INSTALL - pick ONE way

  A) Installer (recommended)
     Close the game, double-click Install.bat. It finds the game in your Steam libraries first (or asks you for the
     folder; to choose a copy yourself: Install.bat -Game "D:\SteamLibrary\steamapps\common\The Saboteur"), backs up every file it
     replaces into <game>\_weaponwheel_backup\, copies the files, checks them, and copies the HUD icons out of your own
     game's packs. To remove it: Uninstall.bat (puts back exactly what was there before).

  B) Saboteur Mod Manager
     Import... > Other file... > pick this zip > Import, then Install. The manager reads saboteur-mod.toml, checks the mod
     against your other mods first, and keeps its own backup (Undo / Uninstall in the manager).
     Then double-click Install-Icons.bat once for the game's weapon icons (it only adds icon files, nothing else).

  C) By hand
     Copy everything inside the "game" folder into your game folder (the one with Saboteur.exe), merging folders.
     Steam: Library > right-click The Saboteur > Manage > Browse local files. Skip dinput8.dll if you already have one.
     Back up scripts\MoreSlots.asi and scripts\MoreSlots.ini first if you have them. Without the icon step the wheel shows
     simple symbols instead of the game's weapon art.

WHAT IT CHANGES
  scripts\MoreSlots.asi, scripts\MoreSlots.ini       the plugin and its settings (replaces MoreSlots, which it is built from)
  SABSE\mods\weaponwheel\main.lua, manifest.lua       the dagger companion (only when SABSE is installed)
  dinput8.dll                                         the ASI loader (only when the game has none; Uninstall.bat keeps it
                                                      if other ASI mods in scripts\ still need it)
  scripts\MoreSlots\*.dds                             HUD icons copied from your game's packs (Install.bat / Install-Icons.bat)
  Saboteur.exe and the game's packs are never modified on disk; the plugin checks the game's code before patching it in
  memory and stays off if it does not recognise it.

SETTINGS (scripts\MoreSlots.ini, restart the game after editing)
  WheelKey=81 (Q)   WheelHoldMs=160   WheelPageSize=12   WheelRadius=90   WheelDagger=1   WheelStepCm=30 (dagger lunge, 0 = off)
  ExtraGunSlots=14  (16 guns; change only while carrying 2 guns or fewer)

KNOWN LIMITS
  - Steam: the plugin was checked against the Steam exe offline (every gate, patch and referenced address). The in-game
    results below were measured on GOG; see the Steam test notes in the release text for what was tried on Steam.
  - Steam updates or "Verify integrity of game files" do not remove this mod (it adds files only).
  - This release includes the new dagger lunge (WheelStepCm). Set WheelStepCm=0 if it misbehaves and report it.
  - SABSE has shown occasional slowdowns in long sessions; the cause is still being investigated.

The game's art is never shipped: icons are extracted from your copy at install time with sab_pack / sab_dtex
(saboteur-modding-tools, MIT licence, see installer\tools\LICENSE-saboteur-modding-tools.txt).
