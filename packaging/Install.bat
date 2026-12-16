@echo off
rem Weapon Wheel for The Saboteur: install (backs up every file it replaces; Uninstall.bat puts them back)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0installer\WeaponWheel.ps1" install %*
