plugins { id("com.android.application") }

android {
    namespace = "com.lim.starter"
    compileSdk = 35
    defaultConfig {
        applicationId = "com.lim.starter.signals"
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"
        ndk { abiFilters += "arm64-v8a" }
    }
    packaging { jniLibs { useLegacyPackaging = false } }
}
