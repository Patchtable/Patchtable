# Checks the tools for the Android build (Windows PowerShell). Call: android\scripts\doctor.ps1
$ok = $true
function Chk($name, [scriptblock]$test, $hint) {
    $r = $false; try { $r = [bool](& $test) } catch { $r = $false }
    if ($r) { Write-Host "  ok     $name" } else { Write-Host "  FEHLT  $name  -> $hint"; $script:ok = $false }
}
Write-Host "Rust:"
Chk "rustc" { (rustc -V) -match 'rustc 1\.(9[5-9]|[1-9][0-9]{2})' } "rustup update stable"
foreach ($t in 'aarch64-linux-android','x86_64-linux-android','armv7-linux-androideabi') {
    Chk "Ziel $t" { (rustup target list --installed) -contains $t } "rustup target add $t"
}
Chk "cargo-ndk" { cargo ndk --version } "cargo install cargo-ndk"
Write-Host "Android:"
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { $env:ANDROID_SDK_ROOT }
Chk "ANDROID_HOME" { $sdk -and (Test-Path $sdk) } "Android Studio installieren; SDK-Ordner (meist %LOCALAPPDATA%\Android\Sdk) als ANDROID_HOME setzen"
Chk "NDK 27.x" { (Test-Path "$sdk\ndk\27.*") -or ($env:ANDROID_NDK_HOME -and (Test-Path $env:ANDROID_NDK_HOME)) } "SDK Manager -> SDK Tools -> NDK (Side by side) 27.2.12479018"
Chk "adb" { (Get-Command adb -ErrorAction SilentlyContinue) -or (Test-Path "$sdk\platform-tools\adb.exe") } "SDK Manager -> Android SDK Platform-Tools"
Chk "Java 17+" { (& java -version 2>&1 | Out-String) -match 'version "(1[7-9]|[2-9][0-9])' } "JDK 17 (Android Studio bringt eines mit: Unterordner jbr)"
if (-not $ok) { exit 1 }
