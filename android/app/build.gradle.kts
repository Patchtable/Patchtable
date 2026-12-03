import java.util.Properties

plugins {
    id("com.android.application")
}

// ---------------------------------------------------------------------------------------------------------------------
// Settings (all can be overridden via -P... or in gradle.properties)
//   -PrustProfile=debug|release   Rust profile for the Gradle run (default: matches the build type)
//   -PrustAbis=arm64-v8a,x86_64   ABIs; tablets: arm64-v8a. x86_64 for the emulator and Intel Chromebooks, x86/armeabi-v7a for 32-bit.
//                                 The CI release builds all four into one APK (arm64-v8a, armeabi-v7a, x86_64, x86).
//   -PversionName=… -PversionCode=…  App version info (CI: release version and sequential number)
//   -PskipRust                    Do not build Rust (jniLibs are already in place)
//   -PcargoNdkExtra="..."         additional arguments for `cargo ndk`
// ---------------------------------------------------------------------------------------------------------------------
val allSupportedAbis = listOf("arm64-v8a", "x86_64", "x86", "armeabi-v7a")
val rustAbis: List<String> = (findProperty("rustAbis") as String? ?: "arm64-v8a,x86_64").split(",").map { it.trim() }.filter { it.isNotEmpty() }
val injectedAbiProp = findProperty("android.injected.build.abi") as String?

// When Android Studio builds specifically for a device/emulator (Run/Debug), build only the matching ABI.
val targetAbis: List<String> = run {
    if (findProperty("rustAbis") != null) {
        rustAbis
    } else if (!injectedAbiProp.isNullOrBlank()) {
        val requested = injectedAbiProp.split(",").map { it.trim() }
        val matched = requested.filter { it in allSupportedAbis }
        if (matched.isNotEmpty()) listOf(matched.first()) else rustAbis
    } else {
        rustAbis
    }
}

val configuredAbiFilters: List<String> = (findProperty("rustAbis") as String?)
    ?.split(",")?.map { it.trim() }?.filter { it.isNotEmpty() }
    ?: allSupportedAbis

val repoRoot: File = rootProject.projectDir.parentFile
val jniLibsDir: File = file("src/main/jniLibs")

val allowDebugSigning: Boolean = (findProperty("allowDebugSigning") as String?)?.toBoolean() == true || System.getenv("PT_ALLOW_DEBUG_SIGNING") == "1"
val hasReleaseKeystore: Boolean = Properties().apply { val f = rootProject.file("keystore.properties"); if (f.exists()) f.inputStream().use { load(it) } }.getProperty("storeFile") != null

android {
    namespace = "de.scarala.patchtable"
    compileSdk = 36
    ndkVersion = "27.2.12479018"

    defaultConfig {
        applicationId = "de.scarala.patchtable"
        minSdk = 26        // Android 8.0: AAudio (niedrige Latenz), Adaptive Icons
        targetSdk = 36     // Since 2026-08-31 Google Play requires at least Android 16 (API 36) for new apps and updates
        // Release build (CI): -PversionName=<version> -PversionCode=<sequential number>; without them, the values for local test builds are used
        versionCode = (findProperty("versionCode") as String?)?.toIntOrNull() ?: 2
        versionName = (findProperty("versionName") as String?) ?: "0.1.1"
        ndk {
            abiFilters += configuredAbiFilters
        }
    }

    // Signing: keystore.properties (storeFile, storePassword, keyAlias, keyPassword) next to this folder.
    // If the file is missing, a release build aborts (audit report 2026-12-01, M-3): it used to silently sign with the debug key,
    // which made it easy to distribute such an APK by accident. To deliberately build with the debug key (trying it out on your
    // own tablet), pass `-PallowDebugSigning=true` or set the environment variable PT_ALLOW_DEBUG_SIGNING=1.
    val ksProps = Properties().apply { val f = rootProject.file("keystore.properties"); if (f.exists()) f.inputStream().use { load(it) } }
    signingConfigs {
        if (ksProps.getProperty("storeFile") != null) {
            create("release") {
                storeFile = rootProject.file(ksProps.getProperty("storeFile"))
                storePassword = ksProps.getProperty("storePassword")
                keyAlias = ksProps.getProperty("keyAlias")
                keyPassword = ksProps.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        debug { isMinifyEnabled = false }
        release {
            isMinifyEnabled = false
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Without a key, the debug key is used only with explicit permission; otherwise `releaseSigningCheck` below fails.
            signingConfig = signingConfigs.findByName("release") ?: if (allowDebugSigning) signingConfigs.getByName("debug") else null
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets["main"].jniLibs.srcDirs(jniLibsDir)
    packaging { jniLibs { keepDebugSymbols += "**/libpt_android.so" } }
    lint { abortOnError = false }
}

dependencies {
    implementation(platform("org.jetbrains.kotlin:kotlin-bom:1.8.22"))
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.core:core:1.15.0")
    // GameActivity 4.x matches android-activity 0.6 (Cargo.lock). Prefab stays OFF: the native side brings android-activity along itself.
    implementation("androidx.games:games-activity:4.4.0")
}

// ---------------------------------------------------------------------------------------------------------------------
// Build Rust: `cargo ndk` places libpt_android.so per ABI into app/src/main/jniLibs/<abi>/
// Prerequisites: rustup targets, `cargo install cargo-ndk`; Gradle finds the NDK via ndkVersion (see docs/ANDROID.md).
// ---------------------------------------------------------------------------------------------------------------------
val ndkDirProvider = androidComponents.sdkComponents.ndkDirectory

fun cargoNdkTask(name: String, release: Boolean) = tasks.register<Exec>(name) {
    group = "rust"
    description = "Baut pt-android (${if (release) "release" else "debug"}) für ${targetAbis.joinToString()}"
    workingDir = repoRoot
    onlyIf { !project.hasProperty("skipRust") }
    doFirst {
        val ndkDir = try {
            ndkDirProvider.orNull?.asFile?.absolutePath
        } catch (_: Exception) { null }
            ?: System.getenv("ANDROID_NDK_HOME")
            ?: System.getenv("ANDROID_NDK_ROOT")
            ?: file("${android.sdkDirectory.absolutePath}/ndk/${android.ndkVersion}").takeIf { it.exists() }?.absolutePath

        if (ndkDir == null || !File(ndkDir).exists()) {
            throw GradleException(
                "Android NDK nicht gefunden!\n" +
                "Bitte installiere das NDK ${android.ndkVersion} in Android Studio:\n" +
                "  1. Oben im Menü: Tools -> SDK Manager (oder Strg+Alt+S -> Appearance & Behavior -> System Settings -> Android SDK)\n" +
                "  2. Reiter 'SDK Tools' anklicken\n" +
                "  3. Unten rechts das Häkchen bei 'Show Package Details' setzen\n" +
                "  4. Unter 'NDK (Side by side)' die Version 27.2.12479018 auswählen\n" +
                "  5. Auf 'Apply' / 'OK' klicken und den Download abschließen."
            )
        }
        environment("ANDROID_NDK_HOME", ndkDir)
        // Save space and time: users rarely need the debug info of the Rust parts
        if (!release && System.getenv("CARGO_PROFILE_DEV_DEBUG") == null) environment("CARGO_PROFILE_DEV_DEBUG", "1")
        // Rust without optimization (opt-level 0) is 10–30× slower on tablets: sound and UI stutter, the CPU meter is permanently
        // in the red. That is why the debug build is optimized too (level 2, quick to build); if you really want opt-level 0:
        // set CARGO_PROFILE_DEV_OPT_LEVEL=0.
        if (!release && System.getenv("CARGO_PROFILE_DEV_OPT_LEVEL") == null) environment("CARGO_PROFILE_DEV_OPT_LEVEL", "2")
    }
    val abiArgs = targetAbis.flatMap { listOf("-t", it) }
    val extra = (findProperty("cargoNdkExtra") as String? ?: "").split(" ").filter { it.isNotBlank() }
    commandLine(listOf("cargo", "ndk") + abiArgs + listOf("--platform", "26", "-o", jniLibsDir.absolutePath, "build", "-p", "pt-android") + (if (release) listOf("--release") else emptyList()) + extra)
}
val cargoNdkDebug = cargoNdkTask("cargoNdkDebug", false)
val cargoNdkRelease = cargoNdkTask("cargoNdkRelease", true)

// Hook the matching Rust run in before the JNI libraries are assembled.
tasks.configureEach {
    if (name == "mergeDebugJniLibFolders" || name == "mergeDebugNativeLibs") dependsOn(cargoNdkDebug)
    if (name == "mergeReleaseJniLibFolders" || name == "mergeReleaseNativeLibs") dependsOn(cargoNdkRelease)
}

// ---------------------------------------------------------------------------------------------------------------------
// Safeguard against accidentally debug-signed release packages (audit report 2026-12-01, M-3).
// Only takes effect when a release package is built (assembleRelease, bundleRelease, packageRelease …); debug builds stay unrestricted.
// ---------------------------------------------------------------------------------------------------------------------
gradle.taskGraph.whenReady {
    val buildsRelease = allTasks.any { t -> t.project == project && Regex("^(assemble|bundle|package)Release$").matches(t.name) }
    if (buildsRelease && !hasReleaseKeystore && !allowDebugSigning) {
        throw GradleException(
            "Release-Build ohne Schlüssel: android/keystore.properties fehlt. Entweder einen Release-Schlüssel eintragen " +
            "(storeFile, storePassword, keyAlias, keyPassword) oder bewusst mit dem Debug-Schlüssel bauen: -PallowDebugSigning=true " +
            "(oder PT_ALLOW_DEBUG_SIGNING=1). / Release build without a signing key: add android/keystore.properties or pass -PallowDebugSigning=true."
        )
    }
}
