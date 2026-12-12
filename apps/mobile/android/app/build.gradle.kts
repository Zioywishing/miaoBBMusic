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
val uiAcceptanceSuffix = providers.gradleProperty("miaobbUiAcceptanceSuffix").orNull
if (uiAcceptanceSuffix != null && !testFixturesRequested) {
    error("An isolated UI acceptance package requires test fixtures")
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
        applicationIdSuffix = uiAcceptanceSuffix
        minSdk = 26
        targetSdk = flutter.targetSdkVersion
        versionCode = flutter.versionCode
        versionName = flutter.versionName
        ndk {
            abiFilters += listOf("arm64-v8a")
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

    sourceSets.getByName("main").jniLibs.setSrcDirs(listOf(layout.buildDirectory.dir("generated/native-libs")))

    packaging {
        jniLibs {
            // Native media/control libraries are packaged for the application ABI.
            useLegacyPackaging = true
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
    // Flutter profile is for device performance measurements; its production
    // Rust side must also be optimized. Fixture profile keeps its debug library.
    val optimized = gradle.startParameter.taskNames.any {
        it.contains("release", ignoreCase = true) || it.contains("profile", ignoreCase = true)
    }
    val rustProfile = if (optimized && !testFixturesRequested) "release" else "debug"
    val fixtureMode = if (testFixturesRequested) "test-fixtures" else "production"
    commandLine(
        "bash",
        repositoryRoot.resolve("apps/mobile/tool/build-rust-android.sh").absolutePath,
        rustProfile,
        fixtureMode,
    )
}

tasks.named("preBuild") {
    dependsOn(buildRustNative)
}
