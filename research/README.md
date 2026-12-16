## Dagger and witnesses - 16 December 2026

Installed MoreSlots 0.9.5 with ASI SHA-256 2ad7403ebfc9b21e6fb6650db9708e19fcf6a59c8ff5b76529c4c7df7a61ad69 and Lua SHA-256 721af42a6f8c802c0d0687f390ab118d219e0b4a10ad1b658b9a2a3baf315a07. Backups in rollback/damage-working-3ac25865 and rollback/pre-swings-1467e716. No pack or executable was replaced.

- 0.9.2 ran both club sequences in hand, but the Lua flag did not prevent the reported phasing. The original clips carry 0.974 and 1.639 units of authored travel. See session/dagger-sequences.json and session/swings-092.txt.
- 0.9.3 uses mel_R_RH_jab_W and Mel_haymaker_Right, both with zero travel, and clears movement flags only on Sean's verified request. The user confirmed right mouse aim, swings and grunts. Matched Sean_MEL_Punch, punch_whoosh and punch_body to WWiseIDTable.bin. Both AI sight lists were empty near pedestrians. See session/swings-093.txt.
- 0.9.4 uses 20-byte object directory nodes per SAVEANDLOAD_ZSABOTEUR/native/src/foes.rs. Check node key against object+4. Live player object at human+0xd78 has vtable fb0924. NPC entries use f9f57c. The Lua export returns at most 12 handles. Live tests recorded 12 confirmed hits and 5 misses. Nine animation samples at object+0x18 showed zero XZ travel. See session/swings-094.txt and session/dagger-travel.txt.
- 0.9.5 removed the hit marker and retained red spatter. Confirmed hits broadcast local panic and noise. Up to 14 units away, unnamed noncombatants can run using Nav.MoveToPoint mode 3 per __MagicNumbers.lua. One hit produced two flee requests. One nearby actor went from 1.6 to 5.2 units away in 1.55 seconds. Samples cover all actors near the scene without identifying victims. Combatants kept their own AI. E played 6c97e7b2 and took health from 100 to zero. See session/swings-095.txt and session/witness-travel.txt.
- Local saboteur-kb MCP verified PlayAnimation 0070f4f0, GetAllCanSee 00742d60, Object.IsHuman 0073c670, SetHealth 00738020, SetFacingDir 00710400 and BroadcastScaryEvent 0070c3c0. DECOMP_ZSABOTEUR commit 60ac70d tracks this release. Both executable checks, 55 Rust tests and the Lua 5.1 simulation passed. Mod checker reports zero declared conflicts, unrelated free_orbit drift and seven unknown checks.
- Limits include no wall raycast on proximity hits, NPC pathfinding dependencies and unverified stealth rewards. In longer sessions some SABSE callback averages exceeded 200 ms. Cause unknown. See session/swings-092.txt and session/swings-095.txt.

Earlier entries below describe older builds.

## Focus recovery � 16 December 2026

Installed MoreSlots 0.9.1, SHA-256 1467e71662cf137cf159a12464bd137833fac1f1655bdb71fc2b9cae75df4757. The previous release and sources are in rollback/pre-focus-DF6838D3. The INI hash prefix remained 284b5d33be1c6537.

- A focus interruption cancels a pending hold, selection or request. A new Q press is required. The worker samples every 500 ms and waits for two quiet polls during active gameplay before repairing an intercepted callback. A working forwarding overlay can remain in front. Distinct forwarding targets are bounded at 12 per interface method and are reused across repeat interruptions.
- Offline evidence includes 52 Rust tests and seven D3D9 previews at 1280x720. With WHEEL_RESET=1 and HOSTILE=1 each preview after Reset matched the normal PNG hash. The verifier reported zero mismatches on both local executables. No native Xbox Game Bar or in-game minimize session was recorded for this build.
- The local saboteur-kb server identified g_Renderer at 0x015cffe8 and the device offset +0x5f68. The shared hook search now covers Present, GetDeviceState and GetDeviceData, with evidence in the updated moreslots manifest. The offline mod checker found no declared conflicts. It reported one Free Orbit difference and nine unknown checks across the installation.
- The 15 December 19:31:18 dump (SHA-256 dd216d7c485e454d25d9cd876c81ffa40aee1c342aa0a8ac56d153d7b1ac8bd6) is a separate unresolved crash. See session/crash-20261215-193118.txt and the corresponding JSON. The exception address Saboteur.exe+0x6db47c maps to unnamed FUN_00adb400+0x7c in the Havok address range. The game read 0x18. The cause and relationship to Game Bar remain unknown.

## Dagger update · build BCFD0510

Installed after the earlier crash report. Select DAGGER with Q. Use left click or F to swing freely. Press E behind a nearby visible enemy for the scripted stealth action. Normal E inputs still reach the game. The free swing uses the existing right-hand melee clip and applies 50 game health points on contact. The E action uses the paired low stab clips and the game kill call. Native stealth scoring, alerts, animation timing, input conflicts and crash prevention still need a live test. The guard at 005b2d1a skips the firearm-only camera path for melee. Both executable checks, 49 Rust tests and the Lua 5.1 simulation passed. Run tools/test_dagger.py with lupa to repeat the simulation.

## Crash 19:10:47, 15 December 2026 (not yet fixed)

Dump: `%LOCALAPPDATA%\CrashDumps\Saboteur.exe.23544.dmp` (parsed with a small stream reader; cdb is not installed).
- c0000005, EIP 0x3CECC6A0 (heap, no module), ESP 0xAA00FD6B (garbage). Stack of thread 34620 holds return addresses into FUN_00856690 (via FUN_008573e0), FUN_00a44820 (294 bytes, ~20 callers) and FUN_00e12b80. Correction 2026-12-15: reading their code shows float/geometry work (spatial queries), not stream parsing or file reads as first written, and the frames may be stale stack slots. The thread's role is unproven. No MoreSlots/wheel or DevMenu frame on it.
- Sequence (MoreSlots.log, DevMenu.log): 19:10:41 DevMenu script-gave WP_MG_Sten_Silencer; bank keeper re-requested all six carried banks (Sten newly, others already resident); 19:10:47.290 wheel selected STEN SILENCER, `holster` issued on the game thread; crash in the same instant, before `draw`.
- Ruled out statically: (1) freed bank-name pointer: LoadBankAsync 0x914B30 copies the name to a local buffer and hashes it (0x914B85-0x914BE6); (2) callback cookie 0: default callback 0x913D20 only queues an event. Re-requesting a resident bank only increments its refcount (+0x88), which is never released (leak, not shown to crash).
- Open: what the stream thread was loading at holster time (Sten model/anim/bank for an item added by script), and whether a draw/holster issued while that load is in flight is the trigger. Reproduce once with a gun picked up normally vs one given by script before changing code.

## Earlier session archive
# Weapon Wheel research handoff · 15 December 2026

## Stop point

GOG PC with MoreSlots is the target. The installed ASI and release/MoreSlots.asi match. The game was closed at handoff. No new build was installed after the crash. Do not playtest the dagger on this build. It draws visibly but attacks do not work and a crash followed selection. The requested E action from behind while equipped and free attacks after drawing are still pending. No input for free attacks has been agreed.

## Evidence

- The last session log in ../evidence/live.log shows 14 simultaneous guns and 20 entries on two pages. See the three live screenshots there. Full plugin log, settings, Lua log extracts, transition tests, crash dump, stack and camera disassembly are in session. The original game saves and plugin backups remain in ../rollback. The dump and logs are private local data.
- Tests at handoff passed 49 of 49. The site verifier reported zero mismatches. See session/tests.txt, sites.txt and build-hashes.txt. These tests do not check live combat.
- Source is in ../src, ../dagger and ../tools. Session Python scripts are historical experiments, including one-off source edits. Do not rerun those edits. The root README documents controls, build and rollback. Preserve the slot layout when loading saves.
- The two Downloads references are under reference. Static inspection of Documents/Sniper.Elite.5/game found IN_GAME_RADIAL_MENU. No live observation of that game. The hub was measured at roughly 62.7% of screen width and 45.4% of height, with radius 31.2% of height. The design uses balanced pages, cream focus, red equipped mark, centered item and category, native HUD textures and drawn fallbacks. The previews use simulated inventories.
- Bin360 is a separate prototype inventory and HUD reference. Earlier investigation counted 18 melee records. The full record listing was not recovered in the final snapshot. See reference/bin360-global-packs.txt, bin360-dagger-files.txt and the dagger pack log. GB_WP_Dagger01 and GB_WP_Fransiska_Dagger01 are distinct. Only the player dagger is in scope. MoreSlots background notes are under reference/moreslots. Animation matches were extracted from REPLACEANIMATION_ZSABOTEUR/docs/inventory/clips.csv.

## Inventory findings

- ExtraGunSlots=14 allows 16 guns total. Current melee storage is slot 25. Selection validates the original pointer and salted handle on the game thread. Hold Q with WheelOnly=1 blocks the normal 1 through 5 shortcuts. WheelOnly=0 restores them. Page changes reset the pointer selection.
- Holster for class fd7134 needed first argument 1. Dynamite to Gewehr and back succeeded in play. RDX was selected separately. Retest the uninterrupted RDX to dynamite to MP40 sequence with charges available. The detonator can be stowed automatically. Bag counts currently show matching records, so one can appear when the HUD shows six. Check the retail accessor 006b7060 on the interfaces at +240 with tables fd687c and fd6ef4 before changing the display.
- SABSE gives WP_MEL_Dagger_DLC via a numeric request. GiveItem can return false even when delivery succeeds. Check actual inventory. CanAdd at 0049ace5 previously rejected storage before AddItem. prepare_melee maintains the +200 override. The player-specific equip check supplies a missing flag for WSMeleeWeapon. The last confirmation was 17:53:43.908. It proves equip only.

## Resume in this order

1. Diagnose the 17:54:01 crash before relaunch. Error.dmp reports c0000005 reading 280 at 005c1a80, EAX zero, ECX 240, return 005b2d4f. The caller checks for a held item at 005b2d1a, then assumes the interface returned by the +198 virtual call exists and adds 240. A missing firearm interface while holding the dagger is the leading explanation. A candidate fix is a narrowly gated check that takes the existing empty branch to 005b2ddc for melee at this caller only. Preserve actual inventory state. Verify executable bytes and add regression tests before installing. This fix has not been applied.
2. Trace the game's existing E interaction and melee action path with the dagger equipped. Preserve ordinary E interactions outside the valid game context. Verify the requested rear stealth action and a separate free attack with and without a target. Candidate paired clips include stealthkill_stab_low and its victim clip. See reference/animation-matches.txt. Clip presence alone does not establish gameplay support. See DECOMP_ZSABOTEUR/names/lua_map.tsv and the installed SABSE DevMenu for API research.
3. Retest switching, counts, all pages and icons, save loading, cancellation and the legacy input toggle. Keep the original save backup. No active watcher is required.

