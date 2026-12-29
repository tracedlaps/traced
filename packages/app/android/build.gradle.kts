// Run by build-android.sh, which builds the Rust library and passes where it is (-PjniLibs) and where Rune's Kotlin is (-PruneHost).
plugins { id("com.android.application") version "9.2.0" }

layout.buildDirectory = file("../../../target/android/gradle")

val version = Regex("""(?m)^version = "(.+)"""").find(file("../Cargo.toml").readText())!!.groupValues[1]

android {
    namespace = "com.tracedlaps.app"
    compileSdk = 36
    ndkVersion = file(System.getenv("ANDROID_NDK_HOME") ?: System.getenv("NDK_HOME")).name // strips the library
    defaultConfig {
        applicationId = "com.tracedlaps.app"
        minSdk = 26
        targetSdk = 36
        versionName = version
        // Must grow each release, or Android won't treat it as an update: 0.2.0 -> 200
        versionCode = version.split(".").fold(0) { code, part -> code * 100 + part.toInt() }
        ndk { debugSymbolLevel = "SYMBOL_TABLE" } // for Play's crash reports
    }
    // Only sideloaded builds update themselves, as src/github/AndroidManifest.xml allows.
    flavorDimensions += "store"
    productFlavors {
        create("github")
        create("play")
    }
    signingConfigs {
        create("release") {
            storeFile = System.getenv("TRACED_KEYSTORE")?.let(::file)
            storePassword = System.getenv("TRACED_KEYSTORE_PASS")
            keyAlias = "traced"
            keyPassword = storePassword
        }
    }
    buildTypes { release { signingConfig = signingConfigs["release"] } }
    sourceSets["main"].jniLibs.directories += property("jniLibs") as String
    sourceSets["main"].kotlin.directories += property("runeHost") as String
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { buildConfig = true }
    lint { checkReleaseBuilds = false }
}

// Sideloads download the whole APK, so compress the library; Play compresses the download itself.
androidComponents {
    onVariants(selector().withFlavor("store" to "github").withBuildType("release")) { it.packaging.jniLibs.useLegacyPackaging = true }
}

dependencies {
    implementation("androidx.core:core:1.12.0")
    implementation("com.google.android.gms:play-services-location:21.3.0")
}
