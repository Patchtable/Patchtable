#!/usr/bin/env bash
# Checks the tools for the Android build (Linux/macOS). Call: android/scripts/doctor.sh
ok=0
chk() { if eval "$2" >/dev/null 2>&1; then echo "  ok     $1"; else echo "  FEHLT  $1  → $3"; ok=1; fi; }
echo "Rust:";    chk "rustc >= 1.95" 'rustc -V | awk "{split(\$2,v,\".\"); exit !(v[1]>1 || v[2]>=95)}"' "rustup update stable"
for t in aarch64-linux-android x86_64-linux-android armv7-linux-androideabi; do
  chk "Ziel $t" "rustup target list --installed | grep -qx $t" "rustup target add $t"
done
chk "cargo-ndk" 'cargo ndk --version' "cargo install cargo-ndk"
echo "Android:"
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
chk "ANDROID_HOME gesetzt und vorhanden" '[ -n "$SDK" ] && [ -d "$SDK" ]' "Android Studio installieren, SDK-Ordner als ANDROID_HOME setzen"
chk "NDK (27.x) unter \$ANDROID_HOME/ndk" 'ls -d "$SDK"/ndk/27.* "${ANDROID_NDK_HOME:-/nonexistent}"' "Android Studio → SDK Manager → SDK Tools → NDK (Side by side) 27.2.12479018"
chk "adb" 'command -v adb || [ -x "$SDK/platform-tools/adb" ]' "SDK Manager → Android SDK Platform-Tools"
chk "Java 17+ (für Gradle)" 'java -version 2>&1 | grep -E "version \"(1[7-9]|[2-9][0-9])"' "JDK 17 installieren (Android Studio bringt eines mit: Ordner jbr)"
exit $ok
