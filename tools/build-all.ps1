# Builds everything this Windows PC can and collects ALL release files in dist\<version>\ (flat, with the names of the release scheme):
#
#   Windows x86_64   (exe, zip)       right here
#   Windows ARM64    (exe, zip)       right here, by cross-building (needs the ARM64 build tools of Visual Studio, see below)
#   Android          (APK with all processor types: ARM 32/64 and Intel 32/64; for Chromebooks and tablets) and the Play Store bundle (.aab)
#   Linux x86_64 + aarch64            comes from the Ubuntu 22.04 VM (command  pt-build  in the guest, see tools\vm\guest-build-ubuntu.sh)
#   macOS universal  (dmg, zip)       comes from the macOS VM (tools\vm\guest-build-macos.sh)
#
# Linux and macOS are built in the VMware VMs; this script picks the files up from the shared folder "Austausch\dist".
# Procedure (every time):  1. Ubuntu VM:  pt-build     2. macOS VM:  bash "/Volumes/VMware Shared Folders/austausch/guest-build-macos.sh"
#                          3. here:       powershell -ExecutionPolicy Bypass -File tools\build-all.ps1
#
#   tools\build-all.ps1                          # everything that works
#   tools\build-all.ps1 -Skip android            # without Android (names: windows-x86_64, windows-aarch64, android, linux, macos)
#   tools\build-all.ps1 -Only windows-x86_64     # only that
#   tools\build-all.ps1 -Test                    # run cargo test --workspace beforehand
#   tools\build-all.ps1 -AndroidKind debug       # debug APK (no own key needed; not for the Play Store)
#   tools\build-all.ps1 -ShareDir <exchange folder>
#
# To be set up once (if something is missing, the step is skipped and the reason is given – nothing aborts):
#   Windows ARM64: Visual Studio Installer > Build Tools 2022 > Individual components > "MSVC v143 - VS 2022 C++ ARM64/ARM64EC build tools (latest)".
#                  This script creates the Rust target aarch64-pc-windows-msvc itself. The ARM exe does not run on this PC (only on Windows on ARM).
#                  Additionally LLVM/Clang (the TLS library ring compiles C code for ARM64 with clang): `winget install LLVM.LLVM`
#                  or in the Visual Studio Installer "C++ Clang tools for Windows". Without Clang cargo aborts with "failed to find tool clang".
#   Android:       Android Studio (SDK Platform 36, NDK 27.2.12479018), ANDROID_HOME set, cargo install cargo-ndk; release key in
#                  android\keystore.properties (docs\ANDROID.md). Without a key only a .debug.apk is produced (no Play Store, no release).
#
# Status: has not been run on a real Windows PC. On the first run watch for error messages (docs\BUILD-ALLE-PLATTFORMEN.md, "Troubleshooting").
param(
  [string[]]$Skip = @(),
  [string[]]$Only = @(),
  [ValidateSet("release", "debug")][string]$AndroidKind = "release",
  [string]$Abis = "arm64-v8a,armeabi-v7a,x86_64,x86",   # Android: all four (ARM 32/64, Intel 32/64 = tablets, phones, Chromebooks, emulator)
  [int]$VersionCode = 0,                                 # Android version code (must rise with every Play upload); 0 = minutes since 2026-01-01
  [string]$ShareDir = "",                                # exchange folder of the VMs (contains "dist") or that "dist" folder itself; empty = D:\VMs\Austausch
  [switch]$Test
)
$ErrorActionPreference = "Stop"
$Root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $Root
$Version = (Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value
if (-not $Version) { throw "Version in Cargo.toml nicht gefunden" }
$Dist = Join-Path $Root "dist\$Version"
New-Item -ItemType Directory -Force -Path $Dist | Out-Null
$Results = [ordered]@{}   # step -> @(status, note); status: ok, skipped, ERROR

function Wanted($name) { if ($Only.Count -gt 0) { return ($Only -contains $name) } return -not ($Skip -contains $name) }
# show the output of programs directly (do not mix it into the return value of the step)
function Run($exe, [string[]]$a) { & $exe @a | Out-Host; if ($LASTEXITCODE -ne 0) { throw "$exe endete mit Code $LASTEXITCODE" } }
function Step($name, [scriptblock]$body) {
  if (-not (Wanted $name)) { $Results[$name] = @("übersprungen", "auf Wunsch"); return }
  Write-Host "`n== $name" -ForegroundColor Cyan
  try {
    $out = @(& $body)
    $note = if ($out.Count -gt 0) { $out[-1] } else { "" }
    if ($note -is [string] -and $note.StartsWith("SKIP:")) { $Results[$name] = @("übersprungen", $note.Substring(5).Trim()); Write-Host "== $name übersprungen: $($Results[$name][1])" -ForegroundColor Yellow }
    else { $Results[$name] = @("ok", "$note"); Write-Host "== $name fertig" -ForegroundColor Green }
  } catch { $Results[$name] = @("FEHLER", "$_"); Write-Host "== $name FEHLGESCHLAGEN: $_" -ForegroundColor Red }
}
# Cargo's real output folder (honours CARGO_TARGET_DIR and build.target-dir); fallback: <repo>\target
function Get-TargetDir {
  try {
    $meta = & cargo metadata --format-version 1 --no-deps 2>$null | Out-String | ConvertFrom-Json
    if ($meta.target_directory) { return [string]$meta.target_directory }
  } catch { }
  if ($env:CARGO_TARGET_DIR) { return [IO.Path]::GetFullPath((Join-Path $Root $env:CARGO_TARGET_DIR)) }
  return (Join-Path $Root "target")
}
# machine type from the PE header: 8664 = x64, AA64 = ARM64 (so that no wrong exe ends up under the wrong name)
function Get-PeMachine($path) {
  # .NET resolves relative paths against the process directory, not the PowerShell location: always pass a full path
  $fs = [IO.File]::OpenRead((Resolve-Path -LiteralPath $path).Path)
  try { $b = New-Object byte[] 4096; [void]$fs.Read($b, 0, 4096); $pe = [BitConverter]::ToInt32($b, 0x3C); return ('{0:X4}' -f [BitConverter]::ToUInt16($b, $pe + 4)) } finally { $fs.Dispose() }
}
function Pack-Windows($arch, $exe, $want) {
  if (-not (Test-Path -LiteralPath $exe)) { throw "Programmdatei nicht gefunden: $exe (cargo build lief durch, legt sie aber woanders ab?)" }
  $exe = (Resolve-Path -LiteralPath $exe).Path
  $m = Get-PeMachine $exe
  if ($m -ne $want) { throw "$exe hat den Maschinentyp $m (erwartet $want)" }
  $name = "patchtable-$Version-windows-$arch"
  Copy-Item $exe "$Dist\$name.exe" -Force
  $parent = Join-Path $env:TEMP "pt-pack"
  $stage = Join-Path $parent $name       # in the ZIP the folder is named like the file (as in the release workflow)
  Remove-Item $parent -Recurse -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force -Path $stage | Out-Null
  Copy-Item $exe (Join-Path $stage "patchtable.exe")
  Copy-Item (Join-Path $Root "LICENSE") $stage
  Copy-Item (Join-Path $Root "crates\pt-app\assets\THIRD-PARTY-LICENSES.txt") $stage
  Compress-Archive -Path $stage -DestinationPath "$Dist\$name.zip" -Force
  Remove-Item $parent -Recurse -Force -ErrorAction SilentlyContinue
  return "$name.exe, $name.zip"
}

if ($Test -and (Wanted "windows-x86_64")) { Write-Host "== cargo test --workspace" -ForegroundColor Cyan; Run "cargo" @("test", "--workspace", "--locked") }

Step "windows-x86_64" {
  Run "cargo" @("build", "--release", "-p", "pt-app", "--locked")
  Pack-Windows "x86_64" (Join-Path (Get-TargetDir) "release\patchtable.exe") "8664"
}

Step "windows-aarch64" {
  # cross-build: needs the ARM64 build tools of Visual Studio (cl.exe for ARM64, libraries); rustup supplies the Rust target.
  $vsw = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
  $hasArm = $false
  if (Test-Path $vsw) {
    $p = & $vsw -products * -latest -requires Microsoft.VisualStudio.Component.VC.Tools.ARM64 -property installationPath 2>$null
    $hasArm = [bool]$p
  }
  if (-not $hasArm) { return "SKIP: ARM64-Buildtools fehlen (Visual-Studio-Installer > Build Tools > Einzelne Komponenten > 'MSVC v143 - VS 2022 C++ ARM64/ARM64EC-Buildtools')" }
  # ring (TLS) compiles C code for Windows ARM64 with Clang; without Clang cargo aborts with "failed to find tool clang".
  $vsPath = @($p)[0]
  $clangDirs = @()
  $cc = Get-Command clang-cl -ErrorAction SilentlyContinue
  if ($cc) { $clangDirs += (Split-Path $cc.Source) }
  $clangDirs += (Join-Path $env:ProgramFiles "LLVM\bin")
  if ($vsPath) { $clangDirs += (Join-Path $vsPath "VC\Tools\Llvm\x64\bin"); $clangDirs += (Join-Path $vsPath "VC\Tools\Llvm\ARM64\bin") }
  $clangDir = $clangDirs | Where-Object { $_ -and (Test-Path (Join-Path $_ "clang-cl.exe")) } | Select-Object -First 1
  if (-not $clangDir) { return "SKIP: Clang fehlt (winget install LLVM.LLVM, oder Visual-Studio-Installer > Einzelne Komponenten > 'C++-Clang-Tools für Windows'); die TLS-Bibliothek ring braucht es für ARM64" }
  $oldPath = $env:PATH; $oldCc = $env:CC_aarch64_pc_windows_msvc
  try {
    $env:PATH = "$clangDir;$env:PATH"
    $env:CC_aarch64_pc_windows_msvc = Join-Path $clangDir "clang-cl.exe"
    Run "rustup" @("target", "add", "aarch64-pc-windows-msvc")
    Run "cargo" @("build", "--release", "-p", "pt-app", "--locked", "--target", "aarch64-pc-windows-msvc")
  } finally {
    $env:PATH = $oldPath; $env:CC_aarch64_pc_windows_msvc = $oldCc
  }
  Pack-Windows "aarch64" (Join-Path (Get-TargetDir) "aarch64-pc-windows-msvc\release\patchtable.exe") "AA64"
}

Step "android" {
  $sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } elseif ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } else { "" }
  if (-not $sdk -or -not (Test-Path $sdk)) { return "SKIP: ANDROID_HOME zeigt nicht auf ein Android-SDK (docs\ANDROID.md, Voraussetzungen)" }
  & cargo ndk --version *> $null
  if ($LASTEXITCODE -ne 0) { return "SKIP: cargo-ndk fehlt (cargo install cargo-ndk)" }
  $map = @{ "arm64-v8a" = "aarch64-linux-android"; "armeabi-v7a" = "armv7-linux-androideabi"; "x86_64" = "x86_64-linux-android"; "x86" = "i686-linux-android" }
  $abiList = $Abis.Split(",") | ForEach-Object { $_.Trim() } | Where-Object { $_ }
  foreach ($a in $abiList) { if (-not $map.ContainsKey($a)) { throw "Unbekanntes ABI '$a'" }; Run "rustup" @("target", "add", $map[$a]) }
  $signed = Test-Path (Join-Path $Root "android\keystore.properties")
  $vc = if ($VersionCode -gt 0) { $VersionCode } else { [int](([DateTime]::UtcNow - [DateTime]"2026-01-01").TotalMinutes) }
  $extra = @("-PrustAbis=$Abis", "-PversionName=$Version", "-PversionCode=$vc")
  if (-not $signed) { $extra += "-PallowDebugSigning=true" }
  Run "powershell" (@("-ExecutionPolicy", "Bypass", "-File", "android\scripts\build.ps1", $AndroidKind) + $extra)
  $apk = Get-ChildItem "android\app\build\outputs\apk\$AndroidKind\*.apk" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  if (-not $apk) { throw "keine APK gefunden" }
  # check that all desired processor types are included
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  $z = [IO.Compression.ZipFile]::OpenRead($apk.FullName)
  try { $names = $z.Entries | ForEach-Object { $_.FullName } } finally { $z.Dispose() }
  foreach ($a in $abiList) { if ($names -notcontains "lib/$a/libpt_android.so") { throw "In der APK fehlt lib/$a/libpt_android.so" } }
  $suffix = if ($signed -and $AndroidKind -eq "release") { "" } else { ".debug" }
  $outName = "patchtable-$Version-android-universal$suffix.apk"
  Copy-Item $apk.FullName "$Dist\$outName" -Force
  $note = $outName
  if ($suffix) { $note += " (Debug-Schlüssel: nur zum Ausprobieren, nicht für Play Store und nicht ins Release)" }
  elseif ($AndroidKind -eq "release") {
    # Play Store bundle: not into the release, hence into a subfolder of its own
    Run "powershell" (@("-ExecutionPolicy", "Bypass", "-File", "android\scripts\build.ps1", "bundle") + $extra)
    $aab = Get-ChildItem "android\app\build\outputs\bundle\release\*.aab" | Select-Object -First 1
    if ($aab) { New-Item -ItemType Directory -Force "$Dist\play-store" | Out-Null; Copy-Item $aab.FullName "$Dist\play-store\patchtable-$Version-android.aab" -Force; $note += ", play-store\patchtable-$Version-android.aab (Versionscode $vc)" }
  }
  return $note
}

# Linux and macOS come from the VMs
function Find-ShareDir {
  if ($ShareDir) { return $ShareDir }
  foreach ($c in @("D:\VMs\Austausch")) { if (Test-Path $c) { return $c } }
  return ""
}
function Collect($platform, $hint) {
  $sd = Find-ShareDir
  # -ShareDir may be the exchange folder (contains "dist") or the "dist" folder itself
  $distDir = ""
  if ($sd) {
    if (Test-Path (Join-Path $sd "dist")) { $distDir = Join-Path $sd "dist" }
    elseif ((Split-Path $sd -Leaf) -eq "dist" -and (Test-Path $sd)) { $distDir = $sd }
  }
  if (-not $distDir) { return "SKIP: Austausch-Ordner nicht gefunden (-ShareDir angeben, z. B. den Ordner, der 'dist' enthaelt). $hint" }
  $files = Get-ChildItem $distDir -File -Filter "patchtable-$Version-$platform-*" -ErrorAction SilentlyContinue
  if (-not $files) { return "SKIP: in $distDir liegt nichts für $Version. $hint" }
  foreach ($f in $files) { Copy-Item $f.FullName (Join-Path $Dist $f.Name) -Force }
  return "$($files.Count) Dateien aus $distDir"
}
Step "linux" { Collect "linux" "In der Ubuntu-VM:  pt-build" }
Step "macos" { Collect "macos" "In der macOS-VM:  bash '/Volumes/VMware Shared Folders/austausch/guest-build-macos.sh'" }

# checksums over all program files (flat, as in the release)
$sumFiles = Get-ChildItem $Dist -File -Filter "patchtable-*" | Sort-Object Name
$sums = $sumFiles | ForEach-Object { "{0}  {1}" -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name }
[IO.File]::WriteAllLines((Join-Path $Dist "SHA256SUMS"), [string[]]$sums, (New-Object Text.UTF8Encoding($false)))

Write-Host "`n================ Ergebnis in $Dist ================" -ForegroundColor Cyan
foreach ($k in $Results.Keys) {
  $st = $Results[$k][0]; $col = switch ($st) { "ok" { "Green" } "FEHLER" { "Red" } default { "Yellow" } }
  Write-Host ("  {0,-17} {1,-12} {2}" -f $k, $st, $Results[$k][1]) -ForegroundColor $col
}
# Which release files are still missing? (required = the release cannot be completed without them; optional = warning only)
$exp = @(
  @("windows-x86_64.exe", 1), @("windows-x86_64.zip", 1), @("windows-aarch64.exe", 0), @("windows-aarch64.zip", 0),
  @("linux-x86_64.tar.gz", 1), @("linux-x86_64.deb", 1), @("linux-x86_64.bin", 1), @("linux-x86_64.rpm", 0), @("linux-x86_64.pkg.tar.zst", 0), @("linux-x86_64.AppImage", 0), @("linux-x86_64.flatpak", 0),
  @("linux-aarch64.tar.gz", 0), @("linux-aarch64.deb", 0), @("linux-aarch64.bin", 0), @("linux-aarch64.rpm", 0), @("linux-aarch64.AppImage", 0), @("linux-aarch64.flatpak", 0),
  @("macos-universal.dmg", 1), @("macos-universal.zip", 1), @("android-universal.apk", 1)
)
Write-Host "`nRelease-Dateien für Version ${Version}:" -ForegroundColor Cyan
foreach ($e in $exp) {
  $n = "patchtable-$Version-$($e[0])"
  if (Test-Path (Join-Path $Dist $n)) { Write-Host "  ok       $n" -ForegroundColor Green }
  else { Write-Host ("  fehlt    $n" + $(if ($e[1]) { "  (Pflicht)" } else { "  (freiwillig)" })) -ForegroundColor $(if ($e[1]) { "Red" } else { "Yellow" }) }
}
# notes on missing files
$dbg = Join-Path $Dist "patchtable-$Version-android-universal.debug.apk"
if ((Test-Path $dbg) -and -not (Test-Path (Join-Path $Dist "patchtable-$Version-android-universal.apk"))) {
  Write-Host "`nAndroid: nur die Debug-APK ist da (kein Release-Schlüssel). Für die Pflichtdatei ...-android-universal.apk zuerst einmalig" -ForegroundColor Yellow
  Write-Host "  powershell -ExecutionPolicy Bypass -File android\scripts\make-keystore.ps1   ausführen und das Skript danach erneut starten (-Only android)." -ForegroundColor Yellow
}
$linuxDone = Test-Path (Join-Path $Dist "patchtable-$Version-linux-x86_64.tar.gz")
if ($linuxDone -and -not (Test-Path (Join-Path $Dist "patchtable-$Version-linux-x86_64.bin"))) {
  Write-Host "`nLinux: es fehlen .bin, AppImage und alle aarch64-Dateien - die Ubuntu-VM hat noch das alte pt-build. In der VM einmal" -ForegroundColor Yellow
  Write-Host "  bash /mnt/hgfs/quellcode/tools/vm/guest-build-ubuntu.sh   ausführen (erneuert pt-build, installiert Kreuz-Compiler und Flatpak), dann  pt-build  und hier  -Only linux." -ForegroundColor Yellow
}
Write-Host "`nWeiter: Dateien prüfen, dann signierte releases.json erzeugen (node tools\release.js --downloads <dieser Ordner> --sign-key ... im Projekt der Webseite)" -ForegroundColor Cyan
Write-Host "und alles mit  gh release upload v$Version dist\$Version\patchtable-* dist\$Version\SHA256SUMS  an den Release-Entwurf hängen (docs\GITHUB-ACTIONS.md, Abschnitt 5)." -ForegroundColor Cyan
if ($Results.Values | Where-Object { $_[0] -eq "FEHLER" }) { exit 1 }
