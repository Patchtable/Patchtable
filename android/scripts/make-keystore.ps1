# Legt den Release-Schlüssel für Android an (einmalig) und schreibt android\keystore.properties.
#   powershell -ExecutionPolicy Bypass -File android\scripts\make-keystore.ps1
# Asks for a password (at least 8 characters, ASCII only, no backslash) and creates android\patchtable-release.jks.
# IMPORTANT: back up the .jks file and the password (password manager + a copy away from the computer) and never share them:
# With a lost key a published app can no longer be updated (in the Play Store "Play App Signing" helps).
# Both files are in .gitignore. Existing files are never overwritten.
param([string]$Alias = "patchtable", [string]$Dname = "CN=Patchtable, O=Scarala, C=DE")
$ErrorActionPreference = "Stop"
$android = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$ks = Join-Path $android "patchtable-release.jks"
$props = Join-Path $android "keystore.properties"
if ((Test-Path $ks) -or (Test-Path $props)) { throw "patchtable-release.jks oder keystore.properties gibt es schon in $android - nichts überschrieben. Zum Neuanlegen die Dateien erst selbst wegsichern und entfernen." }

# keytool suchen: PATH, JAVA_HOME, Android Studio (jbr)
$kt = (Get-Command keytool -ErrorAction SilentlyContinue).Source
if (-not $kt -and $env:JAVA_HOME) { $c = Join-Path $env:JAVA_HOME "bin\keytool.exe"; if (Test-Path $c) { $kt = $c } }
if (-not $kt) {
  foreach ($c in @((Join-Path $env:ProgramFiles "Android\Android Studio\jbr\bin\keytool.exe"), (Join-Path $env:LOCALAPPDATA "Programs\Android Studio\jbr\bin\keytool.exe"))) { if (Test-Path $c) { $kt = $c; break } }
}
if (-not $kt) { throw "keytool nicht gefunden (kommt mit dem JDK; Android Studio bringt es unter ...\Android Studio\jbr\bin mit). JAVA_HOME setzen oder keytool in den PATH legen." }

function Read-Plain($prompt) {
  $s = Read-Host $prompt -AsSecureString
  $b = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($s)
  try { return [Runtime.InteropServices.Marshal]::PtrToStringBSTR($b) } finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($b) }
}
$pw = Read-Plain "Passwort für den Schlüssel (mind. 8 Zeichen)"
if ($pw.Length -lt 8) { throw "Das Passwort ist zu kurz." }
if ($pw -notmatch '^[\x21-\x7E]+$' -or $pw.Contains('\')) { throw "Nur sichtbare ASCII-Zeichen ohne Leerzeichen und ohne Rückwärtsschrägstrich (sonst liest Gradle die Datei falsch)." }
if ((Read-Plain "Passwort wiederholen") -ne $pw) { throw "Die Passwörter sind verschieden." }

$env:PT_KS_PASS = $pw   # pass to keytool via an environment variable so the password does not appear in the process list
try {
  & $kt -genkeypair -keystore $ks -alias $Alias -keyalg RSA -keysize 4096 -validity 10000 -dname $Dname -storepass:env PT_KS_PASS -keypass:env PT_KS_PASS
  if ($LASTEXITCODE -ne 0) { throw "keytool endete mit Code $LASTEXITCODE" }
} finally { Remove-Item Env:\PT_KS_PASS -ErrorAction SilentlyContinue }

$text = "storeFile=patchtable-release.jks`n" + "storePassword=$pw`n" + "keyAlias=$Alias`n" + "keyPassword=$pw`n"
[IO.File]::WriteAllText($props, $text, (New-Object Text.UTF8Encoding($false)))
Write-Host ""
Write-Host "Fertig:" -ForegroundColor Green
Write-Host "  $ks"
Write-Host "  $props   (Passwort im Klartext, nur lokal; steht in .gitignore)"
Write-Host "Jetzt die Schlüsseldatei UND das Passwort sichern. Danach erzeugt tools\build-all.ps1 eine signierte ...-android-universal.apk (und .aab)." -ForegroundColor Yellow
