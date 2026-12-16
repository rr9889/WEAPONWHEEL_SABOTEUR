# Weapon Wheel for The Saboteur · GOG PC

![The weapon wheel open in game: hold Q, aim at a weapon, release to equip](preview/hero.jpg)

This is a fork of the local MoreSlots 0.8 plugin. It occupies scripts/MoreSlots.asi so only one plugin owns the inventory patches. It also installs a small SABSE mod in SABSE/mods/weaponwheel. The game executable and pack files stay unchanged.

## Install

Download `WeaponWheel-<version>.zip` from [Releases](https://github.com/rr9889/WEAPONWHEEL_SABOTEUR/releases) and unzip it anywhere. You need the GOG version of the game and an ASI loader ([Ultimate ASI Loader](https://github.com/ThirteenAG/Ultimate-ASI-Loader/releases), x86 `dinput8.dll`). SABSE is optional: without it the wheel works and the dagger is switched off.

- **Installer:** close the game and run `Install.bat`. It finds the game or asks for the folder, backs up every file it replaces into `_weaponwheel_backup`, checks each copy and copies the HUD icons out of your own game packs. `Uninstall.bat` puts everything back.
- **Saboteur Mod Manager (1.5.0 or later):** choose Import…, then Other file…, then pick the zip. The manager reads the zip's `saboteur-mod.toml`, checks the wheel against your other mods and installs it as an update of MoreSlots. Then run `Install-Icons.bat` once for the weapon icons.
- **By hand:** copy the contents of the zip's `game` folder into the game folder, after backing up `scripts\MoreSlots.asi` and `scripts\MoreSlots.ini`.

The zip contains no game files: the icons are extracted from your copy during installation. `python tools/package.py` builds the zip from this repository.

## Controls

Hold **Q** for 160 ms. Aim with the mouse, or tap the arrow keys to move one sector at a time. Release Q to select. Releasing in the neutral center, pressing Esc, switching to Tab or losing focus cancels the selection. Esc can also pause the game. The world continues moving while you choose.

When more than one page is available, scroll or press Page Up or Page Down while holding Q. Move again after a page change to choose an item. The wheel opens on the equipped item's page. On a single page, scrolling steps around the ring. The small red mark shows the equipped item. Fists puts the held item away.

G carries the original Q binding, including holds. A quick Q tap is also relayed through the DirectInput keyboard state. Tab remains DevMenu. The normal row of 1 through 5 is disabled during gameplay by default. Key 6 remains the MoreSlots melee shortcut.

## Returning from Xbox Game Bar or a minimized window

Version 0.9.1 cancels an interrupted selection and discards pending mouse movement and key taps. After returning to gameplay, release Q and hold it again. If another overlay replaced a callback, allow about one to two seconds of active gameplay for the wheel to reconnect.

The wheel monitors Direct3D 9 Present and both DirectInput reads. It waits for the game to recover its own device and rebuilds the wheel graphics on the render thread. The log in scripts/MoreSlots.log records suspension, resumption, and callback repairs. The previous build and source are backed up locally under rollback/pre-focus-DF6838D3.

## Settings

Edit the [MoreSlots] section of scripts/MoreSlots.ini while the game is closed.

| Setting | Installed value | Meaning |
|---|---:|---|
| WheelKey | 81 | Windows virtual key in decimal. 81 is Q. 0 turns off the wheel and restores the old shortcuts. |
| WheelOnly | 1 | Set to 0 to allow the original 1 through 4 bindings and the MoreSlots cycle key. |
| WheelHoldMs | 160 | Delay before opening, 0 to 600 milliseconds. |
| WheelRadius | 90 | Mouse travel in relative counts. Lower is quicker. |
| WheelPageSize | 12 | Maximum wedges per page, 6 to 26. Pages are balanced. 26 keeps the whole inventory on one page. |
| ExtraGunSlots | 14 | Adds 0 to 14 slots to the original two. Full inventories can still exchange items. |
| Melee | 1 | Enable the melee slot. |
| WheelDagger | 1 | Request the DLC dagger from the game's own item system on selection if the melee slot is empty. Requires SABSE. |

**Saves** — Keep the same slot count for saves made with this mod. If moving back to a smaller layout, use a backup made under that layout. The extra guns and melee slot are indexed in the save. An earlier build might lose them or interpret the wrong item as melee.

## Local build and recovery

Use PowerShell from this folder. The installer targets the local GOG installation with the original MoreSlots 0.8, its HUD art and SABSE already installed.

- `./install.ps1 status` shows hashes and settings.
- `cargo test --lib` exercises the i686 inventory and wheel logic. `python tools/verify_sites.py "C:\Saboteur\The Saboteur\Saboteur.exe"` checks the executable windows using pefile.
- `./install.ps1 build` uses Rust i686-pc-windows-msvc and Visual Studio 2022 Community with the x86 C++ toolchain. Use VCVARS32 to point to another vcvars32.bat.
- `./install.ps1 install` verifies the existing plugin, saves the original plugin and INI under rollback, and installs the release. The optional local sab_pack and sab_dtex tools read additional inventory art from the installed game. Built-in silhouettes cover missing icons.
- `./install.ps1 restore` puts the original plugin and INI back and removes the companion. It does not change saved games.
- `cargo run --example wheel_preview -- "C:\Saboteur\The Saboteur\scripts\MoreSlots" preview 1280 720` renders illustrative inventories using a real D3D9 device and synthetic counts. See evidence for live run data.

## Implementation

The mod uses the prototype radial HUD research, the local DevMenu DirectInput implementation and the MoreSlots inventory, bank and D3D9 work. The wheel is drawn with the installed Saboteur art, GDI type and custom shapes. The Sniper Elite 5 references guided geometry and hierarchy. No files from that game are installed.

The game thread snapshots carried guns, equippable bag items, melee and fists. Unequippable inventory records such as papers are excluded. Only the game thread resolves a selection using the original item pointer and salted handle. A stale selection cancels instead of drawing the replacement. The reserve display uses the retail HUD interface. Stowed guns can report zero loaded rounds when the game returns their ammo to the pool. The bag count is the number of matching carried item records.

The dagger request contains only a numeric token. The Lua companion calls Inventory.GiveItem with a fixed template name. The plugin admits Sean's dagger during inventory validation, restores its storage override and supplies the player-specific equip flag. Diagnostics appear in scripts/MoreSlots.log and SABSE/SABSE.log.
 
## Dagger controls in MoreSlots 0.9.5

Select **DAGGER** with Q. Hold **right mouse** to face the camera direction with a focus reticle. Tap **left mouse** or **F** to swing. The two right-hand attacks alternate. They use the installed animations with zero authored travel. Release the attack button and tap again after each swing.

Press **E** behind a nearby character for the scripted rear takedown. While holding the dagger, E is reserved for this action. Choose **FISTS** to use ordinary interactions. Native stealth scores and alert suppression are unverified.

A free swing can hit a human NPC in front within 2.05 game units, including a bystander. It takes 50 health points. The camera reticle is a facing aid. The game checks positions and facing at contact. Geometry occlusion is not guaranteed by the nearby actor lookup. A brief on-screen red spray requires a health decrease. There is no hit marker. The mod uses Sean's own melee voice and the game's whoosh and impact sounds.

Confirmed ordinary hits send the game a local panic event and an AI sound cue. Unnamed pedestrians within seven units can react by hearing. Others out to fourteen units need sight of Sean. Up to twelve nearby actors are considered. Nearby civilians receive a panic run through the game navigation system, which chooses a path based on local geometry. Named actors and combatants keep their own AI. Rear takedowns require a witness to trigger a panic event. No global alarm level is forced.

The ASI checks the animation ID and the exact item still in Sean's hand. The companion looks up nearby actors through the ASI when the AI visibility lists have no viable target. See research/session for live logs and pack metadata. Repeat the offline checks with cargo test --lib and python tools/test_dagger.py using lupa.

## Look (15 December 2026)

Palette and type follow the native HUD: warm black wedges, aged-parchment highlight and ammo tags (the weapon card), a deep-red rim and equipped mark (the minimap ring), and Rockwell Bold slab-serif lettering (Georgia Bold where Rockwell is not installed). The previous source is kept as research/native.cpp.before-restyle.
