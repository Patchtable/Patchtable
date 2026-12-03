@echo off
rem Startet setup-vmware.ps1 ohne Aenderung der Ausfuehrungsrichtlinie. Beispiele:  setup-vmware.cmd -DryRun   |   setup-vmware.cmd -Start
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0setup-vmware.ps1" %*
pause
