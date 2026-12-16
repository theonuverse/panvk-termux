// The Android app: Kotlin + Jetpack Compose Material 3 Expressive. Built by ../build.sh, which first builds the Rust core into ../out/lib.
// The sources keep the layout of the old no-Gradle build: src/ (Kotlin), res/, AndroidManifest.xml; app/test/ holds the pure-Kotlin host tests.
plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}
android {
    namespace = "com.termux.pave"
    compileSdk = 37
    defaultConfig { applicationId = "com.termux.pave"; minSdk = 29; targetSdk = 34; versionCode = 1; versionName = "0.1" }
    sourceSets["main"].apply {
        manifest.srcFile("AndroidManifest.xml")
        java.directories.add("src")
        kotlin.directories.add("src")
        res.srcDir("res")
        jniLibs.srcDir("../out/lib")
    }
    // The APK must be signed with the key Termux itself is signed with (sharedUserId com.termux); the password comes from the environment, never from the repo.
    signingConfigs.create("termux") {
        storeFile = file(System.getenv("KEY") ?: "${rootDir}/testkey.jks")
        storePassword = System.getenv("TWL_KS_PASS"); keyAlias = System.getenv("KEY_ALIAS") ?: "alias"; keyPassword = System.getenv("TWL_KS_PASS")
    }
    buildTypes.getByName("release") { signingConfig = signingConfigs["termux"]; isMinifyEnabled = true; isShrinkResources = false; proguardFiles("proguard-rules.pro") }
    packaging.jniLibs.useLegacyPackaging = true // extractNativeLibs: the app dlopens libtwl_core.so by path
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
    buildFeatures { compose = true }
    lint { checkReleaseBuilds = false }
}
dependencies {
    implementation("androidx.compose.material3:material3:1.5.0")
    implementation("androidx.compose.ui:ui:1.12.0")
    // the icons of DisplayControls, as in kvmdroid; R8 keeps only those used
    implementation("androidx.compose.material:material-icons-extended:1.7.8")
    implementation("androidx.activity:activity-compose:1.10.1")
}
