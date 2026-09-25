plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

val releaseStoreFile = providers.environmentVariable("MIAOBB_ANDROID_STORE_FILE").orNull
val releaseStorePassword = providers.environmentVariable("MIAOBB_ANDROID_STORE_PASSWORD").orNull
val releaseKeyAlias = providers.environmentVariable("MIAOBB_ANDROID_KEY_ALIAS").orNull
val releaseKeyPassword = providers.environmentVariable("MIAOBB_ANDROID_KEY_PASSWORD").orNull
val testFixturesRequested = providers.environmentVariable("MIAOBB_MOBILE_TEST_FIXTURES").orNull == "1"
val mediaProbeRequested = providers.environmentVariable("MIAOBB_MEDIA_PROBE").orNull == "1"

if (mediaProbeRequested && gradle.startParameter.taskNames.any { it.contains("release", ignoreCase = true) }) {
    error("Media probe is test-only and cannot be used by an Android release build")
}

if (testFixturesRequested && gradle.startParameter.taskNames.any { it.contains("release", ignoreCase = true) }) {
    error("MIAOBB_MOBILE_TEST_FIXTURES is test-only and cannot be used by an Android release build")
}

android {
    namespace = "com.miaobb.music.miaobbmusic_mobile"
    compileSdk = flutter.compileSdkVersion
    ndkVersion = flutter.ndkVersion

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        applicationId = "com.miaobb.music.miaobbmusic_mobile"
        if (mediaProbeRequested) applicationIdSuffix = ".mediaprobe"
        minSdk = 26
        targetSdk = flutter.targetSdkVersion
        versionCode = flutter.versionCode
        versionName = flutter.versionName
        ndk {
            abiFilters += if (testFixturesRequested) {
                listOf("x86_64")
            } else {
                listOf("arm64-v8a")
            }
        }
    }

    signingConfigs {
        if (releaseStoreFile != null && releaseStorePassword != null && releaseKeyAlias != null && releaseKeyPassword != null) {
            create("release") {
                storeFile = file(releaseStoreFile)
                storePassword = releaseStorePassword
                keyAlias = releaseKeyAlias
                keyPassword = releaseKeyPassword
            }
        }
    }

    buildTypes {
        release {
            signingConfig = signingConfigs.findByName("release")
            isMinifyEnabled = true
            isShrinkResources = true
        }
    }

    packaging {
        jniLibs {
            // Media CLI executables must live in the OS-managed nativeLibraryDir.
            useLegacyPackaging = true
            // Preserve the exact toolchain bytes audited in build.json.
            keepDebugSymbols += setOf("**/libmiaobb_ffmpeg.so", "**/libmiaobb_ffprobe.so")
            excludes += setOf("lib/armeabi-v7a/**", "lib/x86/**")
            if (!testFixturesRequested) {
                excludes += "lib/x86_64/**"
            }
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

flutter {
    source = "../.."
}

val repositoryRoot = rootProject.projectDir.resolve("../../..").canonicalFile
val buildRustNative by tasks.registering(Exec::class) {
    workingDir(repositoryRoot)
    val rustProfile = if (gradle.startParameter.taskNames.any { it.contains("release", ignoreCase = true) }) "release" else "debug"
    val fixtureMode = if (testFixturesRequested) "test-fixtures" else "production"
    commandLine(
        "bash",
        repositoryRoot.resolve("apps/mobile/tool/build-rust-android.sh").absolutePath,
        rustProfile,
        fixtureMode,
    )
}

tasks.named("preBuild") {
    if (!mediaProbeRequested) dependsOn(buildRustNative)
}
