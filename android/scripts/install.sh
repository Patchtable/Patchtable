#!/usr/bin/env bash
# Install the APK via adb on the connected tablet (USB debugging on) or the emulator and start it.
#   android/scripts/install.sh [debug|release]
set -euo pipefail
cd "$(dirname "$0")/.."
v="${1:-debug}"
apk="app/build/outputs/apk/$v/app-$v.apk"
[ -f "$apk" ] || { echo "Nicht gefunden: $apk – zuerst android/scripts/build.sh $v"; exit 1; }
adb install -r "$apk"
adb shell am start -n de.scarala.patchtable/.MainActivity
echo "Protokoll: adb logcat -s Patchtable:V RustStdoutStderr:V"
