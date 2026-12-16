@echo off
rem Weapon Wheel for The Saboteur: uninstall (restores the files the installer replaced)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0installer\WeaponWheel.ps1" uninstall %*
