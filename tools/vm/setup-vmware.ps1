<#
.SYNOPSIS
  Richtet unter VMware Workstation die Linux-VMs fuer Patchtable ein: ISO-Downloads (mit Pruefsummenkontrolle), VMs anlegen, Austausch-Ordner.

.DESCRIPTION
  Legt (nur wenn noch nicht vorhanden) an:
    Ubuntu22  Build-VM   Ubuntu 22.04 LTS Desktop   4 Kerne, 8 GB RAM, 60 GB Platte  (hier wird gebaut und paketiert)
    Arch      Test-VM    Arch Linux                 2 Kerne, 4 GB RAM, 30 GB
    Debian12  Test-VM    Debian 12 (Live, GNOME)    2 Kerne, 4 GB RAM, 25 GB
    Fedora    Test-VM    Fedora Workstation (aktuell) 2 Kerne, 4 GB RAM, 30 GB
    OpenSuse  Test-VM    openSUSE Tumbleweed (nur mit -Only OpenSuse oder -Alle)
  ISOs kommen von den offiziellen Servern; die Pruefsumme wird gegen die Datei des jeweiligen Projekts geprueft.
  Das Skript installiert die Linux-Systeme nicht selbst (das macht der Installer in der VM); danach laufen die Skripte
  guest-build-ubuntu.sh bzw. guest-test-vm.sh im Gast (siehe ERSTE-SCHRITTE.md im Ordner Austausch).
  Mehrfaches Ausfuehren ist ungefaehrlich: Vorhandenes wird nicht ueberschrieben (ISO: nur bei falscher Pruefsumme neu geladen).

.PARAMETER Root        Zielordner fuer alles (Standard D:\VMs): ISO\, <VM>\, Austausch\
.PARAMETER Only        Nur diese VMs: Ubuntu22, Arch, Debian12, Fedora, OpenSuse (Komma-getrennt)
.PARAMETER Alle        Auch openSUSE Tumbleweed
.PARAMETER SourceDir   Quelltext von Patchtable-Rust (Standard: zwei Ordner ueber diesem Skript; wird der Build-VM schreibgeschuetzt als Ordner "quellcode" gezeigt)
.PARAMETER HardwareVersion  VMware-Hardwareversion der VMs (Standard 19 = Workstation 16.2 und neuer)
.PARAMETER SkipDownload  Keine ISOs laden (vorhandene Dateien im Ordner ISO\ werden benutzt)
.PARAMETER NoCreate    Nur ISOs laden, keine VMs anlegen
.PARAMETER InstallVMware  VMware Workstation Pro per winget installieren, falls nicht gefunden
.PARAMETER Start       Danach die Build-VM starten
.PARAMETER DryRun      Nur anzeigen, was passieren wuerde (liest Pruefsummenlisten, laedt und aendert nichts)

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\setup-vmware.ps1 -DryRun
  powershell -ExecutionPolicy Bypass -File .\setup-vmware.ps1 -Start
  powershell -ExecutionPolicy Bypass -File .\setup-vmware.ps1 -Only Ubuntu22,Arch
#>
[CmdletBinding()]
param(
  [string]$Root = 'D:\VMs',
  [string[]]$Only,
  [switch]$Alle,
  [string]$SourceDir,
  [string]$HardwareVersion = '19',
  [switch]$SkipDownload,
  [switch]$NoCreate,
  [switch]$InstallVMware,
  [switch]$Start,
  [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# Via setup-vmware.cmd or -File, quotation marks arrive as part of the value ('D:\VMs'): remove them
$quotes = [char[]]@([char]39, [char]34)
$Root = $Root.Trim().Trim($quotes).Trim()
if (-not $SourceDir) {
  $scriptDir = $PSScriptRoot
  if (-not $scriptDir) { $scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path }
  $SourceDir = Split-Path -Parent (Split-Path -Parent $scriptDir)
}
$SourceDir = $SourceDir.Trim().Trim($quotes).Trim()
$ProgressPreference = 'SilentlyContinue'
try { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12 } catch { }

# ------------------------------------------------------------------------------------------------ Output
function Write-Step([string]$t) { Write-Host ''; Write-Host "== $t" -ForegroundColor Cyan }
function Write-Ok([string]$t)   { Write-Host "  [ok]  $t" -ForegroundColor Green }
function Write-Info([string]$t) { Write-Host "        $t" }
function Write-Warn2([string]$t) { Write-Host "  [!]   $t" -ForegroundColor Yellow }
function Write-Dry([string]$t)  { Write-Host "  [dry] $t" -ForegroundColor DarkGray }

# ------------------------------------------------------------------------------------------------ Katalog
# GuestOS: identifier for VMware (only determines presets; debian11-64 also works for Debian 12)
$Catalog = [ordered]@{
  Ubuntu22 = @{ Titel = 'Ubuntu 22.04 LTS (Build-VM)';  GuestOS = 'ubuntu-64';        Cpu = 4; RamGB = 8; DiskGB = 60; Rolle = 'build'; Quelle = 'ubuntu' }
  Arch     = @{ Titel = 'Arch Linux (Test)';            GuestOS = 'other6xlinux-64';  Cpu = 2; RamGB = 4; DiskGB = 30; Rolle = 'test';  Quelle = 'arch' }
  Debian12 = @{ Titel = 'Debian 12 (Test)';             GuestOS = 'debian11-64';      Cpu = 2; RamGB = 4; DiskGB = 25; Rolle = 'test';  Quelle = 'debian' }
  Fedora   = @{ Titel = 'Fedora Workstation (Test)';    GuestOS = 'fedora-64';        Cpu = 2; RamGB = 4; DiskGB = 30; Rolle = 'test';  Quelle = 'fedora' }
  OpenSuse = @{ Titel = 'openSUSE Tumbleweed (Test)';   GuestOS = 'opensuse-64';      Cpu = 2; RamGB = 4; DiskGB = 30; Rolle = 'test';  Quelle = 'opensuse' }
}
$Default = @('Ubuntu22', 'Arch', 'Debian12', 'Fedora')

if ($Only -and $Only.Count -gt 0) {
  $Selected = @()
  foreach ($n in $Only) {
    $hit = $Catalog.Keys | Where-Object { $_ -ieq $n.Trim() }
    if (-not $hit) { throw "Unbekannte VM '$n'. Erlaubt: $($Catalog.Keys -join ', ')" }
    $Selected += $hit
  }
} elseif ($Alle) {
  $Selected = @($Catalog.Keys)
} else {
  $Selected = $Default
}

# ------------------------------------------------------------------------------------------------ Hilfsfunktionen
function Get-Text([string]$Url) {
  $r = Invoke-WebRequest -Uri $Url -UseBasicParsing -TimeoutSec 90
  $c = $r.Content
  if ($c -is [byte[]]) { $c = [Text.Encoding]::UTF8.GetString($c) }
  return [string]$c
}

function Get-Sha256([string]$Path) {
  return (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}

function Write-TextFile([string]$Path, [string]$Text) {
  # UTF-8 without BOM, Unix line endings (scripts for Linux, VMX files)
  $enc = New-Object System.Text.UTF8Encoding($false)
  [IO.File]::WriteAllText($Path, ($Text -replace "`r`n", "`n"), $enc)
}

# ------------------------------------------------------------------------------------------------ ISO sources (official servers, checksum from the project's file)
function Resolve-Ubuntu {
  $base = 'https://releases.ubuntu.com/22.04/'
  $t = Get-Text ($base + 'SHA256SUMS')
  $m = [regex]::Match($t, '(?m)^([0-9a-f]{64}) \*?(ubuntu-22\.04(?:\.\d+)?-desktop-amd64\.iso)\s*$')
  if (-not $m.Success) { throw 'Ubuntu 22.04 Desktop-ISO steht nicht in SHA256SUMS' }
  return [pscustomobject]@{ Name = $m.Groups[2].Value; Url = $base + $m.Groups[2].Value; Sha256 = $m.Groups[1].Value }
}

function Resolve-Arch {
  $mirrors = @('https://geo.mirror.pkgbuild.com/iso/latest/', 'https://mirrors.kernel.org/archlinux/iso/latest/', 'https://mirror.rackspace.com/archlinux/iso/latest/')
  $errs = @()
  foreach ($base in $mirrors) {
    try {
      $t = Get-Text ($base + 'sha256sums.txt')
      $m = [regex]::Match($t, '(?m)^([0-9a-f]{64})\s+(archlinux-\d{4}\.\d{2}\.\d{2}-x86_64\.iso)\s*$')
      if ($m.Success) {
        $name = $m.Groups[2].Value
        $urls = @($base + $name)
        foreach ($o in $mirrors) { if ($o -ne $base) { $urls += ($o + $name) } }
        return [pscustomobject]@{ Name = $name; Url = $urls[0]; Urls = $urls; Sha256 = $m.Groups[1].Value }
      }
      $errs += "$base : keine ISO in sha256sums.txt"
    } catch { $errs += "$base : $($_.Exception.Message)" }
  }
  throw ('Arch-ISO nicht gefunden. ' + ($errs -join ' | '))
}

function Resolve-Debian {
  # Debian 12 is "oldstable": first the fixed path, otherwise look for the highest 12.x in the archive
  $bases = @('https://cdimage.debian.org/cdimage/archive/latest-oldstable-live/amd64/iso-hybrid/')
  try {
    $idx = Get-Text 'https://cdimage.debian.org/cdimage/archive/'
    $dirs = [regex]::Matches($idx, 'href="(12\.\d+\.\d+-live)/"') | ForEach-Object { $_.Groups[1].Value } | Sort-Object { [version]($_ -replace '-live$', '') } -Descending
    foreach ($d in @($dirs)) { $bases += "https://cdimage.debian.org/cdimage/archive/$d/amd64/iso-hybrid/" }
  } catch { Write-Warn2 "Debian-Archivliste nicht lesbar: $($_.Exception.Message)" }
  foreach ($base in $bases) {
    try {
      $t = Get-Text ($base + 'SHA256SUMS')
      $m = [regex]::Match($t, '(?m)^([0-9a-f]{64})\s+\*?(debian-live-12\.\d+\.\d+-amd64-gnome\.iso)\s*$')
      if ($m.Success) { return [pscustomobject]@{ Name = $m.Groups[2].Value; Url = $base + $m.Groups[2].Value; Sha256 = $m.Groups[1].Value } }
    } catch { }
  }
  throw 'Debian-12-Live-ISO nicht gefunden. Von Hand laden (https://www.debian.org/CD/live/, aeltere Versionen im Archiv) und als debian-live-12.x.y-amd64-gnome.iso in den Ordner ISO\ legen.'
}

function Resolve-Fedora {
  $j = ConvertFrom-Json (Get-Text 'https://fedoraproject.org/releases.json')
  $c = @($j | Where-Object { $_.arch -eq 'x86_64' -and $_.variant -eq 'Workstation' -and $_.subvariant -eq 'Workstation' -and $_.link -like '*.iso' -and ([string]$_.version) -match '^\d+$' })
  if ($c.Count -eq 0) { throw 'Keine Fedora-Workstation-ISO in releases.json' }
  $best = $c | Sort-Object { [int]$_.version } -Descending | Select-Object -First 1
  return [pscustomobject]@{ Name = [IO.Path]::GetFileName([string]$best.link); Url = [string]$best.link; Sha256 = ([string]$best.sha256).ToLowerInvariant() }
}

function Resolve-OpenSuse {
  $name = 'openSUSE-Tumbleweed-GNOME-Live-x86_64-Current.iso'
  $base = 'https://download.opensuse.org/tumbleweed/iso/'
  $t = Get-Text ($base + $name + '.sha256')
  $m = [regex]::Match($t, '(?m)^\s*([0-9a-fA-F]{64})')
  if (-not $m.Success) { throw 'openSUSE-Pruefsumme nicht lesbar' }
  return [pscustomobject]@{ Name = $name; Url = $base + $name; Sha256 = $m.Groups[1].Value.ToLowerInvariant() }
}

function Resolve-Iso([string]$Quelle) {
  switch ($Quelle) {
    'ubuntu'   { return Resolve-Ubuntu }
    'arch'     { return Resolve-Arch }
    'debian'   { return Resolve-Debian }
    'fedora'   { return Resolve-Fedora }
    'opensuse' { return Resolve-OpenSuse }
  }
}

function Save-Iso($Iso, [string]$IsoDir) {
  $dest = Join-Path $IsoDir $Iso.Name
  if (Test-Path -LiteralPath $dest) {
    Write-Info "pruefe vorhandene Datei $($Iso.Name) ..."
    if ((Get-Sha256 $dest) -eq $Iso.Sha256) { Write-Ok "$($Iso.Name) vorhanden, Pruefsumme stimmt"; return $dest }
    Write-Warn2 "$($Iso.Name): Pruefsumme stimmt nicht - wird neu geladen"
    Remove-Item -LiteralPath $dest -Force
  }
  $part = $dest + '.part'
  $urls = @($Iso.Url)
  if ($Iso.PSObject.Properties['Urls']) { $urls = @($Iso.Urls) }
  $got = $false
  foreach ($u in $urls) {
    Write-Info "lade $u"
    Write-Info '(kann unterbrochen und mit demselben Aufruf fortgesetzt werden)'
    & curl.exe -L --fail --retry 5 --retry-delay 5 --connect-timeout 30 -C - --progress-bar -o $part $u
    $code = $LASTEXITCODE
    # 33 = "range not satisfiable": the .part file is already complete; the checksum decides
    if (($code -eq 0 -or $code -eq 33) -and (Test-Path -LiteralPath $part)) { $got = $true; break }
    Write-Warn2 "Download von dieser Quelle fehlgeschlagen (curl-Code $code)"
  }
  if (-not $got) { throw "Download fehlgeschlagen fuer $($Iso.Name) (alle Quellen versucht)" }
  Write-Info 'pruefe Pruefsumme ...'
  $h = Get-Sha256 $part
  if ($h -ne $Iso.Sha256) {
    Remove-Item -LiteralPath $part -Force
    throw "Pruefsumme falsch fuer $($Iso.Name) (erwartet $($Iso.Sha256), erhalten $h). Datei wurde verworfen; bitte noch einmal starten."
  }
  Move-Item -LiteralPath $part -Destination $dest -Force
  Write-Ok "$($Iso.Name) geladen und geprueft"
  return $dest
}

# ------------------------------------------------------------------------------------------------ VMware finden
function Find-VMware {
  $cands = New-Object System.Collections.Generic.List[string]
  foreach ($k in @('HKLM:\SOFTWARE\WOW6432Node\VMware, Inc.\VMware Workstation', 'HKLM:\SOFTWARE\VMware, Inc.\VMware Workstation')) {
    if (Test-Path $k) {
      $p = (Get-ItemProperty $k).PSObject.Properties['InstallPath']
      if ($p -and $p.Value) { $cands.Add([string]$p.Value) }
    }
  }
  if (${env:ProgramFiles(x86)}) { $cands.Add((Join-Path ${env:ProgramFiles(x86)} 'VMware\VMware Workstation')) }
  $cands.Add((Join-Path $env:ProgramFiles 'VMware\VMware Workstation'))
  foreach ($c in $cands) {
    if ((Test-Path (Join-Path $c 'vmrun.exe')) -and (Test-Path (Join-Path $c 'vmware-vdiskmanager.exe'))) { return $c }
  }
  return $null
}

# ------------------------------------------------------------------------------------------------ VMX schreiben
function New-VmxText($Key, $Def, [string]$IsoPath, [string]$Austausch, [string]$Quellcode) {
  $L = New-Object System.Collections.Generic.List[string]
  $a = { param($k, $v) $L.Add("$k = `"$v`"") }
  & $a '.encoding' 'UTF-8'
  & $a 'config.version' '8'
  & $a 'virtualHW.version' $HardwareVersion
  & $a 'displayName' ("Patchtable - " + $Def.Titel)
  & $a 'guestOS' $Def.GuestOS
  & $a 'firmware' 'efi'
  & $a 'uefi.secureBoot.enabled' 'FALSE'
  & $a 'numvcpus' ([string]$Def.Cpu)
  & $a 'cpuid.coresPerSocket' ([string]$Def.Cpu)
  & $a 'memsize' ([string]($Def.RamGB * 1024))
  & $a 'mem.hotadd' 'FALSE'
  # PCIe ports (as created by the wizard)
  & $a 'pciBridge0.present' 'TRUE'
  foreach ($i in 4..7) {
    & $a "pciBridge$i.present" 'TRUE'
    & $a "pciBridge$i.virtualDev" 'pcieRootPort'
    & $a "pciBridge$i.functions" '8'
  }
  & $a 'vmci0.present' 'TRUE'
  & $a 'hpet0.present' 'TRUE'
  # disk (grows on demand) and installation medium
  & $a 'scsi0.present' 'TRUE'
  & $a 'scsi0.virtualDev' 'lsilogic'
  & $a 'scsi0:0.present' 'TRUE'
  & $a 'scsi0:0.fileName' "$Key.vmdk"
  & $a 'sata0.present' 'TRUE'
  & $a 'sata0:1.present' 'TRUE'
  & $a 'sata0:1.deviceType' 'cdrom-image'
  & $a 'sata0:1.fileName' $IsoPath
  & $a 'sata0:1.startConnected' 'TRUE'
  & $a 'floppy0.present' 'FALSE'
  # Netz (NAT), Ton, USB
  & $a 'ethernet0.present' 'TRUE'
  & $a 'ethernet0.connectionType' 'nat'
  & $a 'ethernet0.virtualDev' 'vmxnet3'
  & $a 'ethernet0.addressType' 'generated'
  & $a 'ethernet0.wakeOnPcktRcv' 'FALSE'
  & $a 'sound.present' 'TRUE'
  & $a 'sound.virtualDev' 'hdaudio'
  & $a 'sound.fileName' '-1'
  & $a 'sound.autoDetect' 'TRUE'
  & $a 'usb.present' 'TRUE'
  & $a 'ehci.present' 'TRUE'
  & $a 'usb_xhci.present' 'TRUE'
  # graphics: 3D acceleration (Patchtable draws with OpenGL/EGL)
  & $a 'mks.enable3d' 'TRUE'
  & $a 'svga.graphicsMemoryKB' '524288'
  # shared folders and clipboard
  $n = 1
  if ($Quellcode) { $n = 2 }
  & $a 'sharedFolder.option' 'alwaysEnabled'
  & $a 'sharedFolder.maxNum' ([string]$n)
  & $a 'sharedFolder0.present' 'TRUE'
  & $a 'sharedFolder0.enabled' 'TRUE'
  & $a 'sharedFolder0.readAccess' 'TRUE'
  & $a 'sharedFolder0.writeAccess' 'TRUE'
  & $a 'sharedFolder0.hostPath' $Austausch
  & $a 'sharedFolder0.guestName' 'austausch'
  & $a 'sharedFolder0.expiration' 'never'
  if ($Quellcode) {
    & $a 'sharedFolder1.present' 'TRUE'
    & $a 'sharedFolder1.enabled' 'TRUE'
    & $a 'sharedFolder1.readAccess' 'TRUE'
    & $a 'sharedFolder1.writeAccess' 'FALSE'
    & $a 'sharedFolder1.hostPath' $Quellcode
    & $a 'sharedFolder1.guestName' 'quellcode'
    & $a 'sharedFolder1.expiration' 'never'
  }
  & $a 'hgfs.mapRootShare' 'TRUE'
  & $a 'hgfs.linkRootShare' 'TRUE'
  & $a 'isolation.tools.hgfs.disable' 'FALSE'
  & $a 'isolation.tools.copy.disable' 'FALSE'
  & $a 'isolation.tools.paste.disable' 'FALSE'
  & $a 'isolation.tools.dnd.disable' 'FALSE'
  & $a 'tools.syncTime' 'TRUE'
  & $a 'tools.upgrade.policy' 'upgradeAtPowerCycle'
  & $a 'powerType.powerOff' 'soft'
  & $a 'powerType.powerOn' 'soft'
  & $a 'powerType.suspend' 'soft'
  & $a 'powerType.reset' 'soft'
  return (($L -join "`n") + "`n")
}

# ================================================================================================ Ablauf
Write-Host 'Patchtable - VMware-Einrichtung' -ForegroundColor White
Write-Info "Zielordner: $Root"
Write-Info "VMs:        $($Selected -join ', ')"
if ($DryRun) { Write-Warn2 'Trockenlauf: es wird nichts geladen oder angelegt.' }

# ---- 1. Voraussetzungen
Write-Step '1/5  Voraussetzungen'
if ($PSVersionTable.PSVersion.Major -lt 5) { throw 'PowerShell 5 oder neuer noetig.' }
if (-not (Get-Command curl.exe -ErrorAction SilentlyContinue)) { throw 'curl.exe fehlt (gehoert zu Windows 10 ab 1803 und Windows 11).' }

$vmwDir = Find-VMware
if (-not $vmwDir -and $InstallVMware) {
  if (-not (Get-Command winget -ErrorAction SilentlyContinue)) { throw 'winget nicht gefunden: VMware Workstation Pro bitte von Hand installieren (Broadcom Support Portal, Anmeldung noetig).' }
  if ($DryRun) { Write-Dry 'winget install -e --id VMware.WorkstationPro' }
  else {
    Write-Info 'installiere VMware Workstation Pro per winget (Bestaetigungsfenster der Benutzerkontensteuerung beachten) ...'
    & winget install -e --id VMware.WorkstationPro --accept-package-agreements --accept-source-agreements
    $vmwDir = Find-VMware
  }
}
if ($vmwDir) {
  Write-Ok "VMware Workstation: $vmwDir"
} elseif (-not $NoCreate -and -not $DryRun) {
  throw 'VMware Workstation nicht gefunden. Installieren (Broadcom Support Portal, kostenlos fuer private Nutzung; Anmeldung noetig) oder mit -InstallVMware per winget, dann erneut starten. Mit -NoCreate werden nur die ISOs geladen.'
} else {
  Write-Warn2 'VMware Workstation nicht gefunden (fuer den Trockenlauf / -NoCreate unerheblich).'
}

try {
  $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
  if ($cpu -and $cpu.PSObject.Properties['VirtualizationFirmwareEnabled'] -and $cpu.VirtualizationFirmwareEnabled -eq $false) {
    Write-Warn2 'Virtualisierung (Intel VT-x / AMD-V) ist im BIOS/UEFI ausgeschaltet. Ohne sie starten die VMs nicht.'
  }
  $cs = Get-CimInstance Win32_ComputerSystem
  if ($cs -and $cs.PSObject.Properties['HypervisorPresent'] -and $cs.HypervisorPresent) {
    Write-Warn2 'Windows nutzt gerade Hyper-V (WSL2, Core-Isolierung o. ae.). VMware laeuft dann im Kompatibilitaetsmodus: langsamer, 3D-Beschleunigung kann fehlen. Fuer die GUI-Tests besser ausschalten (bcdedit /set hypervisorlaunchtype off, Neustart).'
  }
  $ramGB = [math]::Round($cs.TotalPhysicalMemory / 1GB)
  $need = 0
  foreach ($k in $Selected) { $need += $Catalog[$k].RamGB }
  Write-Info "Arbeitsspeicher des PCs: $ramGB GB; alle gewaehlten VMs zusammen: $need GB (nicht alle muessen gleichzeitig laufen)"
} catch { }

$driveName = $Root.Substring(0, 1)
try {
  $free = (Get-PSDrive -Name $driveName -ErrorAction Stop).Free
  $needGB = 14 + (($Selected | ForEach-Object { [math]::Ceiling($Catalog[$_].DiskGB * 0.5) } | Measure-Object -Sum).Sum)
  $freeGB = [math]::Floor($free / 1GB)
  if ($freeGB -lt $needGB) { Write-Warn2 "Auf $driveName`: sind nur $freeGB GB frei; empfohlen sind mindestens $needGB GB (ISOs rund 12 GB, Platten wachsen mit)." }
  else { Write-Ok "Platz auf $driveName`: $freeGB GB frei" }
} catch { Write-Warn2 "Freien Platz auf $driveName`: konnte ich nicht ermitteln." }

# ---- 2. Folders
Write-Step '2/5  Ordner'
$IsoDir = Join-Path $Root 'ISO'
$ShareDir = Join-Path $Root 'Austausch'
foreach ($d in @($Root, $IsoDir, $ShareDir, (Join-Path $ShareDir 'dist'))) {
  if ($DryRun) { Write-Dry "Ordner $d" }
  elseif (-not (Test-Path $d)) { New-Item -ItemType Directory -Path $d | Out-Null; Write-Ok "angelegt: $d" }
  else { Write-Info "vorhanden: $d" }
}
$useSource = $false
if (Test-Path -LiteralPath $SourceDir) { $useSource = $true } else { Write-Warn2 "Quelltextordner '$SourceDir' nicht gefunden: die Build-VM bekommt keinen Ordner 'quellcode' (-SourceDir angeben)." }

# ---- 3. ISOs
Write-Step '3/5  ISO-Dateien'
$IsoPaths = @{}
$Problems = @()
foreach ($k in $Selected) {
  $def = $Catalog[$k]
  Write-Host "  $($def.Titel)" -ForegroundColor White
  try {
    $iso = Resolve-Iso $def.Quelle
  } catch {
    Write-Warn2 "$k : $($_.Exception.Message)"
    $Problems += "$k : $($_.Exception.Message)"
    continue
  }
  Write-Info "$($iso.Name)"
  Write-Info "SHA-256 (vom Projekt): $($iso.Sha256)"
  $target = Join-Path $IsoDir $iso.Name
  if ($DryRun -or $SkipDownload) {
    if ($DryRun) { Write-Dry "wuerde laden: $($iso.Url)" }
    if (Test-Path -LiteralPath $target) { $IsoPaths[$k] = $target; Write-Info 'Datei ist schon da (nicht geprueft)' }
    elseif ($SkipDownload) {
      $any = Get-ChildItem -LiteralPath $IsoDir -Filter '*.iso' -ErrorAction SilentlyContinue | Where-Object { $_.Name -like ($iso.Name -replace '\d+(\.\d+)*', '*') } | Select-Object -First 1
      if ($any) { $IsoPaths[$k] = $any.FullName; Write-Info "benutze vorhandene Datei $($any.Name)" } else { Write-Warn2 "keine ISO fuer $k im Ordner ISO\" }
    }
    continue
  }
  try { $IsoPaths[$k] = Save-Iso $iso $IsoDir } catch { Write-Warn2 $_.Exception.Message; $Problems += "$k : $($_.Exception.Message)" }
}

# ---- 4. VMs
Write-Step '4/5  Virtuelle Maschinen'
$vmxPaths = @{}
if ($NoCreate) { Write-Info 'uebersprungen (-NoCreate)' }
else {
  foreach ($k in $Selected) {
    $def = $Catalog[$k]
    $dir = Join-Path $Root $k
    $vmx = Join-Path $dir "$k.vmx"
    $vmxPaths[$k] = $vmx
    if (Test-Path -LiteralPath $vmx) { Write-Ok "$k : vorhanden ($vmx) - unveraendert"; continue }
    if (-not $IsoPaths.ContainsKey($k)) { Write-Warn2 "$k : keine ISO, VM wird nicht angelegt"; $Problems += "$k : keine ISO, VM nicht angelegt"; $vmxPaths.Remove($k); continue }
    if ($DryRun) { Write-Dry "$k : $($def.Cpu) Kerne, $($def.RamGB) GB RAM, $($def.DiskGB) GB Platte -> $vmx"; continue }
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    $vmdk = Join-Path $dir "$k.vmdk"
    & (Join-Path $vmwDir 'vmware-vdiskmanager.exe') -c -s "$($def.DiskGB)GB" -a lsilogic -t 0 $vmdk | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "vmware-vdiskmanager ist fehlgeschlagen (Code $LASTEXITCODE) fuer $vmdk" }
    $src = $null
    if ($def.Rolle -eq 'build' -and $useSource) { $src = (Resolve-Path -LiteralPath $SourceDir).Path }
    Write-TextFile $vmx (New-VmxText $k $def $IsoPaths[$k] $ShareDir $src)
    Write-Ok "$k : angelegt ($($def.Cpu) Kerne, $($def.RamGB) GB RAM, $($def.DiskGB) GB Platte) -> $vmx"
  }
}

# ---- 5. scripts for the guest and guide
Write-Step '5/5  Skripte und Anleitung im Austausch-Ordner'
$here = $PSScriptRoot
if (-not $here) { $here = Split-Path -Parent $MyInvocation.MyCommand.Path }
foreach ($f in @('guest-build-ubuntu.sh', 'guest-test-vm.sh', 'guest-build-macos.sh')) {
  $srcFile = Join-Path $here $f
  if (-not (Test-Path -LiteralPath $srcFile)) { Write-Warn2 "$f fehlt neben diesem Skript (tools\vm\)"; continue }
  if ($DryRun) { Write-Dry "kopiere $f nach $ShareDir" }
  else { Write-TextFile (Join-Path $ShareDir $f) ([IO.File]::ReadAllText($srcFile)); Write-Ok "$f -> $ShareDir" }
}
$guide = @'
# Erste Schritte nach der Installation im Gast

Die VMs sind angelegt und starten vom ISO. Installiere das Linux-System wie gewohnt (Benutzer mit Passwort anlegen, Standardeinstellungen).
Danach in der VM ein Terminal oeffnen. Die gemeinsamen Ordner sind erst nach den VMware-Werkzeugen sichtbar, deshalb dieser Dreisprung:

## Ubuntu 22.04 (Build-VM)
    sudo apt-get update && sudo apt-get install -y open-vm-tools open-vm-tools-desktop fuse3
    sudo mkdir -p /mnt/hgfs && sudo vmhgfs-fuse .host:/ /mnt/hgfs -o allow_other
    bash /mnt/hgfs/austausch/guest-build-ubuntu.sh
Danach ab- und anmelden, dann:  pt-build   (baut, paketiert, legt alles in Austausch\dist)

## Test-VMs
Debian 12:
    sudo apt-get update && sudo apt-get install -y open-vm-tools open-vm-tools-desktop fuse3
Fedora:
    sudo dnf install -y open-vm-tools open-vm-tools-desktop fuse3
openSUSE:
    sudo zypper install -y open-vm-tools open-vm-tools-desktop fuse3
Arch (zuerst mit "archinstall" installieren, ISO entfernen, neu starten):
    sudo pacman -Syu --needed open-vm-tools gtkmm3 fuse3 && sudo systemctl enable --now vmtoolsd vmware-vmblock-fuse

Dann bei allen:
    sudo mkdir -p /mnt/hgfs && sudo vmhgfs-fuse .host:/ /mnt/hgfs -o allow_other
    bash /mnt/hgfs/austausch/guest-test-vm.sh
Danach:  pt-install   (Paket der Distribution)   oder   pt-install-tar   (Archiv mit install.sh)

## Fehler "Error -107 cannot open connection" bei vmhgfs-fuse
Die gemeinsamen Ordner sind in der VM nicht freigeschaltet oder die VMware-Werkzeuge laufen nicht.
1. In VMware: VM > Settings > Options > Shared Folders > "Always enabled" waehlen; darunter muessen die Ordner "austausch" (und bei Ubuntu "quellcode") stehen und angehakt sein. Das geht auch bei laufender VM.
2. Im Gast pruefen:  vmware-hgfsclient   (muss "austausch" ausgeben)  und  systemctl status open-vm-tools
3. Laeuft der Dienst nicht: VM neu starten (nach der Installation von open-vm-tools noetig), dann den mount-Befehl noch einmal.

## macOS (selbst installierte VM)
Bauen: Terminal oeffnen und
    bash "/Volumes/VMware Shared Folders/austausch/guest-build-macos.sh"
Das Skript installiert bei Bedarf die Xcode Command Line Tools (Fenster bestaetigen, danach das Skript noch einmal starten) und Rust,
prueft zuerst den macOS-Zweig (cargo check -p pt-vst), baut Intel und Apple Silicon und erzeugt Patchtable.app, .zip und .dmg
in ~/Patchtable-dist (und in Austausch\dist). Das Log liegt in ~/Patchtable-build.log - bei Fehlern bitte weitergeben.
Der macOS-Zweig ist noch nie auf einem Mac gebaut worden: Fehler beim ersten Mal sind moeglich und normal.
Ohne gemeinsame Ordner (VMware-Werkzeuge fehlen): in macOS Systemeinstellungen > Allgemein > Teilen "Entfernte Anmeldung" einschalten,
dann in Windows (cmd, nicht PowerShell):
    cmd /c "tar -C <Projektordner> --exclude=target --exclude=.git -cf - . | ssh BENUTZER@VM-IP ""mkdir -p ~/Patchtable-Rust-src && tar -C ~/Patchtable-Rust-src -xf -"""
Danach in macOS:  bash ~/Patchtable-Rust-src/tools/vm/guest-build-macos.sh
Ergebnis holen:   scp "BENUTZER@VM-IP:Patchtable-dist/*" <Austausch-Ordner>\dist\
Hinweis: Die Grafik in macOS-VMs hat kein Metal; ob das Fenster dort sauber zeichnet, ist offen. Der Bau selbst funktioniert trotzdem.

## Gut zu wissen
- Nach der Installation im Gast die ISO trennen: VM > Settings > CD/DVD > "Use physical drive" oder "Connect at power on" ausschalten.
- Snapshot anlegen, sobald das System und die Werkzeuge laufen (VM > Snapshot > Take Snapshot).
- Fenster und Grafik: in VM > Settings > Display muss "Accelerate 3D graphics" an sein (ist voreingestellt).
- Teste jede Distribution in der X11- und in der Wayland-Sitzung (Anmeldebildschirm > Zahnrad).
- Die Latenz von Ton und MIDI laesst sich in einer VM nicht seriös beurteilen.
'@
if ($DryRun) { Write-Dry "schreibe ERSTE-SCHRITTE.md nach $ShareDir" }
else { Write-TextFile (Join-Path $ShareDir 'ERSTE-SCHRITTE.md') $guide; Write-Ok 'ERSTE-SCHRITTE.md geschrieben' }

# ---- Start
if ($Start -and -not $DryRun -and -not $NoCreate) {
  $first = $Selected | Where-Object { $Catalog[$_].Rolle -eq 'build' } | Select-Object -First 1
  if (-not $first) { $first = $Selected | Select-Object -First 1 }
  if ($first -and $vmxPaths.ContainsKey($first)) {
    Write-Step "Starte $first"
    & (Join-Path $vmwDir 'vmrun.exe') -T ws start $vmxPaths[$first] gui
    if ($LASTEXITCODE -ne 0) { Write-Warn2 "vmrun meldet Code $LASTEXITCODE - die VM laesst sich auch in VMware Workstation ueber Datei > Oeffnen starten." }
  }
}

# ---- Zusammenfassung
Write-Host ''
Write-Host '== Fertig' -ForegroundColor Cyan
if ($Problems.Count -gt 0) {
  Write-Host '  NICHT ERLEDIGT (Skript nach dem Beheben einfach noch einmal starten):' -ForegroundColor Yellow
  foreach ($pr in $Problems) { Write-Host "    $pr" -ForegroundColor Yellow }
}
if ($vmxPaths.Count -gt 0) {
  Write-Host '  VMs in VMware Workstation oeffnen: Datei > Oeffnen und die .vmx-Datei waehlen:'
  foreach ($k in $vmxPaths.Keys) { Write-Host "    $($vmxPaths[$k])" }
}
Write-Host "  Austausch-Ordner (in den VMs: /mnt/hgfs/austausch): $ShareDir"
Write-Host "  Anleitung fuer die Schritte im Gast: $(Join-Path $ShareDir 'ERSTE-SCHRITTE.md')"
Write-Host '  Reihenfolge: 1. Ubuntu22 installieren, guest-build-ubuntu.sh, pt-build   2. Test-VMs installieren, guest-test-vm.sh, pt-install' -ForegroundColor White
