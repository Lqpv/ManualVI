@echo off
title Manual 6 custom - Uninstall
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\install.ps1" -Uninstall -Interactive
echo.
pause
