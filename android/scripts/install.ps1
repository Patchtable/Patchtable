# Install the APK via adb on the connected tablet or the emulator and start it.
#   android\scripts\install.ps1 [debug|release]
param([string]$Variant = "debug")
$apk = Join-Path $PSScriptRoot "..\app\build\outputs\apk\$Variant\app-$Variant.apk"
if (-not (Test-Path $apk)) { Write-Host "Nicht gefunden: $apk - zuerst android\scripts\build.ps1 $Variant"; exit 1 }
adb install -r $apk
adb shell am start -n de.scarala.patchtable/.MainActivity
Write-Host "Protokoll: adb logcat -s Patchtable:V RustStdoutStderr:V"
