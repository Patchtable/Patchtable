#!/usr/bin/env bash
# Builds Patchtable for Android tablets (Linux/macOS).
#   android/scripts/build.sh debug      → app/build/outputs/apk/debug/app-debug.apk
#   android/scripts/build.sh release    → app/build/outputs/apk/release/app-release.apk
#   android/scripts/build.sh bundle     → app/build/outputs/bundle/release/app-release.aab
# Further Gradle arguments are passed through, e.g. -PrustAbis=arm64-v8a
set -euo pipefail
cd "$(dirname "$0")/.."
what="${1:-debug}"; shift || true
case "$what" in
  debug)   task=assembleDebug ;;
  release) task=assembleRelease ;;
  bundle)  task=bundleRelease ;;
  *) echo "Aufruf: $0 debug|release|bundle [Gradle-Argumente]"; exit 2 ;;
esac
./gradlew "$task" "$@"
