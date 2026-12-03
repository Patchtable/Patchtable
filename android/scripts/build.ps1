# Builds Patchtable for Android tablets (Windows PowerShell).
#   android\scripts\build.ps1 debug      -> app\build\outputs\apk\debug\app-debug.apk
#   android\scripts\build.ps1 release    -> app\build\outputs\apk\release\app-release.apk
#   android\scripts\build.ps1 bundle     -> app\build\outputs\bundle\release\app-release.aab
# Further Gradle arguments are passed through, e.g. -PrustAbis=arm64-v8a
param([string]$What = "debug", [Parameter(ValueFromRemainingArguments = $true)]$Rest)
$task = switch ($What) { "debug" { "assembleDebug" } "release" { "assembleRelease" } "bundle" { "bundleRelease" } default { Write-Host "Aufruf: build.ps1 debug|release|bundle"; exit 2 } }
Push-Location (Join-Path $PSScriptRoot "..")
try { & .\gradlew.bat $task @Rest; exit $LASTEXITCODE } finally { Pop-Location }
