#!/usr/bin/env bash
# Builds the universal Patchtable.app from the two Rust programs (Intel + Apple silicon) and packs it as
#   <Ausgabeordner>/patchtable-<Version>-macos-universal.zip   (ditto, App-Paket)
#   <Ausgabeordner>/patchtable-<Version>-macos-universal.dmg
# Prerequisite (macOS): target/x86_64-apple-darwin/release/patchtable and target/aarch64-apple-darwin/release/patchtable
# Usage:  tools/ci/package-macos.sh <version> <output folder>
# Environment (optional): MACOS_MIN_VERSION (default 10.13) is written to LSMinimumSystemVersion in Info.plist.
#
# Signing and notarisation only if these environment variables are set (from secrets in GitHub Actions):
#   MACOS_CERT_P12_BASE64, MACOS_CERT_PASSWORD, MACOS_SIGN_IDENTITY       -> Developer-ID-Signatur (Hardened Runtime)
#   MACOS_NOTARY_APPLE_ID, MACOS_NOTARY_PASSWORD, MACOS_NOTARY_TEAM_ID    -> notarisation and stapling the ticket
# If any of them is missing, only ad-hoc signing is done (runs on your own Mac after right-click -> Open).
# Output for GitHub Actions: signed=true|false and notarized=true|false in $GITHUB_OUTPUT (if set).
set -euo pipefail

version="${1:?Aufruf: $0 <Version> <Ausgabeordner>}"
out="${2:?Aufruf: $0 <Version> <Ausgabeordner>}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"

base="${version%%-*}"                      # only the numeric part (Info.plist requires x.y.z)
work="$root/build-macos"
app="$work/Patchtable.app"
tmp="${RUNNER_TEMP:-/tmp}"
stem="patchtable-${version}-macos-universal"
signed=false
notarized=false
keychain=""

cleanup() {
  [[ -n "$keychain" ]] && security delete-keychain "$keychain" >/dev/null 2>&1 || true
  rm -f "$tmp/pt-cert.p12"
}
trap cleanup EXIT

for t in x86_64-apple-darwin aarch64-apple-darwin; do
  [[ -f "target/$t/release/patchtable" ]] || { echo "Fehlt: target/$t/release/patchtable" >&2; exit 1; }
done

rm -rf "$work"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$out"

# 1) universal program and Info.plist
lipo -create -output "$app/Contents/MacOS/patchtable" \
  target/x86_64-apple-darwin/release/patchtable target/aarch64-apple-darwin/release/patchtable
chmod +x "$app/Contents/MacOS/patchtable"
lipo -info "$app/Contents/MacOS/patchtable"

cp docs/packaging/Info.plist.example "$app/Contents/Info.plist"
# licence texts into the app bundle (GPL-3.0-or-later and third-party components; the app also shows them under Help → Licences …)
cp LICENSE "$app/Contents/Resources/LICENSE"
cp crates/pt-app/assets/THIRD-PARTY-LICENSES.txt "$app/Contents/Resources/THIRD-PARTY-LICENSES.txt"
pb=/usr/libexec/PlistBuddy
"$pb" -c "Set :CFBundleShortVersionString $base" "$app/Contents/Info.plist"
"$pb" -c "Set :CFBundleVersion $base" "$app/Contents/Info.plist"
# Lowest supported macOS version: Intel part from 10.13 (High Sierra), Apple silicon technically starts only at 11.0 (Big Sur).
# The value must match the MACOSX_DEPLOYMENT_TARGET of the Intel build (release.yml, repository variable MACOS_MIN_VERSION).
min_os="${MACOS_MIN_VERSION:-10.13}"
[[ "$min_os" =~ ^[0-9]{1,2}\.[0-9]{1,2}$ ]] || { echo "MACOS_MIN_VERSION ist keine Versionsnummer: $min_os" >&2; exit 1; }
"$pb" -c "Set :LSMinimumSystemVersion $min_os" "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

# 2) program icon: the finished assets/Patchtable.icns (generated from assets/icon.svg and checked in) goes into the app bundle.
#    Only if it is missing is it built here from the SVG (rsvg-convert or, present on every Mac, qlmanage).
#    Without an icon the build aborts: an app bundle without .icns shows only the empty default icon in "Applications".
make_icns() {
  local iconset="$work/Patchtable.iconset" png="$work/icon_1024.png"
  mkdir -p "$iconset"
  if command -v rsvg-convert >/dev/null 2>&1; then
    rsvg-convert -w 1024 -h 1024 assets/icon.svg -o "$png"
  else
    # qlmanage (macOS preview service) renders SVG without extra programs; it writes <file>.png
    qlmanage -t -s 1024 -o "$work" assets/icon.svg >/dev/null 2>&1
    mv "$work/icon.svg.png" "$png"
  fi
  for s in 16 32 128 256 512; do
    sips -z "$s" "$s" "$png" --out "$iconset/icon_${s}x${s}.png" >/dev/null
    sips -z "$((s * 2))" "$((s * 2))" "$png" --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
  done
  iconutil -c icns "$iconset" -o "$app/Contents/Resources/Patchtable.icns"
}
if [[ -f assets/Patchtable.icns ]]; then
  cp assets/Patchtable.icns "$app/Contents/Resources/Patchtable.icns"
elif [[ -f Patchtable.icns ]]; then
  cp Patchtable.icns "$app/Contents/Resources/Patchtable.icns"
else
  echo "assets/Patchtable.icns fehlt – baue das Symbol aus assets/icon.svg"
  make_icns   # set -e: an error ends the script (not inside an if condition, otherwise it would go unnoticed)
fi
[[ -s "$app/Contents/Resources/Patchtable.icns" ]] || { echo "Patchtable.icns fehlt im App-Paket" >&2; exit 1; }
# the file name without extension must match CFBundleIconFile in Info.plist
[[ "$("$pb" -c 'Print :CFBundleIconFile' "$app/Contents/Info.plist")" == "Patchtable" ]] || { echo "CFBundleIconFile ist nicht „Patchtable“" >&2; exit 1; }
touch "$app"   # Finder and Dock re-read the icon

# 3) Signieren
if [[ -n "${MACOS_CERT_P12_BASE64:-}" && -n "${MACOS_CERT_PASSWORD:-}" && -n "${MACOS_SIGN_IDENTITY:-}" ]]; then
  echo "Signiere mit Developer-ID-Zertifikat (Hardened Runtime)"
  keychain="$tmp/pt-build.keychain-db"
  kpw="$(uuidgen)"
  security create-keychain -p "$kpw" "$keychain"
  security set-keychain-settings -lut 21600 "$keychain"
  security unlock-keychain -p "$kpw" "$keychain"
  printf '%s' "$MACOS_CERT_P12_BASE64" | base64 --decode > "$tmp/pt-cert.p12"
  security import "$tmp/pt-cert.p12" -P "$MACOS_CERT_PASSWORD" -A -t cert -f pkcs12 -k "$keychain"
  rm -f "$tmp/pt-cert.p12"
  security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$kpw" "$keychain" >/dev/null
  # add the keychain to the search list
  # shellcheck disable=SC2046
  security list-keychains -d user -s "$keychain" $(security list-keychains -d user | tr -d '"')

  # Third-party VST3 plugins are usually signed differently: without this exception the Hardened Runtime blocks loading them.
  ent="$work/entitlements.plist"
  cat > "$ent" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>com.apple.security.cs.disable-library-validation</key><true/>
</dict>
</plist>
PLIST
  codesign --force --deep --options runtime --timestamp --entitlements "$ent" --sign "$MACOS_SIGN_IDENTITY" "$app"
  codesign --verify --deep --strict --verbose=2 "$app"
  signed=true

  # 4) notarise (optional, only useful with a Developer ID signature)
  if [[ -n "${MACOS_NOTARY_APPLE_ID:-}" && -n "${MACOS_NOTARY_PASSWORD:-}" && -n "${MACOS_NOTARY_TEAM_ID:-}" ]]; then
    echo "Notarisiere (kann einige Minuten dauern)"
    ditto -c -k --keepParent "$app" "$work/notarize.zip"
    xcrun notarytool submit "$work/notarize.zip" \
      --apple-id "$MACOS_NOTARY_APPLE_ID" --password "$MACOS_NOTARY_PASSWORD" --team-id "$MACOS_NOTARY_TEAM_ID" --wait
    xcrun stapler staple "$app"
    xcrun stapler validate "$app"
    notarized=true
  else
    echo "Hinweis: Keine Notarisierungs-Zugangsdaten – die App ist signiert, aber nicht notarisiert (Gatekeeper warnt weiterhin)."
  fi
else
  echo "Hinweis: Kein Developer-ID-Zertifikat – ad-hoc-Signatur (nur für den eigenen Mac; andere Macs: Rechtsklick -> Öffnen)."
  codesign --force --deep --sign - "$app"
fi

# 5) ZIP and DMG
ditto -c -k --keepParent "$app" "$out/$stem.zip"

dmgsrc="$work/dmg"
mkdir -p "$dmgsrc"
cp -R "$app" "$dmgsrc/"
ln -s /Applications "$dmgsrc/Applications"
hdiutil create -volname "Patchtable" -srcfolder "$dmgsrc" -ov -format UDZO "$out/$stem.dmg"
if [[ "$signed" == true ]]; then
  codesign --force --timestamp --sign "$MACOS_SIGN_IDENTITY" "$out/$stem.dmg"
fi

rm -rf "$work"
ls -l "$out/$stem.zip" "$out/$stem.dmg"
if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
  echo "signed=$signed" >> "$GITHUB_OUTPUT"
  echo "notarized=$notarized" >> "$GITHUB_OUTPUT"
fi
