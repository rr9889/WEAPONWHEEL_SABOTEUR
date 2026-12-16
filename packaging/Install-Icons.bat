@echo off
rem Weapon Wheel: copy the game's own HUD icons out of your installed packs into scripts\MoreSlots (adds icon files only)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0installer\WeaponWheel.ps1" icons %*
