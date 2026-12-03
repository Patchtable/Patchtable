# R8 ist abgeschaltet (isMinifyEnabled = false), weil die Rust-Seite Methoden von MainActivity per JNI über ihren Namen aufruft.
# Prüfbericht 01.12.2026, M-3: Verkleinern/Verschleiern (isMinifyEnabled = true, isShrinkResources = true) ist als Folgeaufgabe vorbereitet,
# aber NICHT eingeschaltet, weil es nur auf einem echten Tablet geprüft werden kann (Start, Tastatur, Teilen, Datei öffnen).
# Beim Einschalten gelten mindestens diese Regeln:
-keep class de.scarala.patchtable.MainActivity { *; }
-keepclasseswithmembernames class * { native <methods>; }
-keep class androidx.core.content.FileProvider { *; }
-keep class com.google.androidgamesdk.** { *; }
-keep class androidx.games.** { *; }
