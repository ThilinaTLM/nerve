// Packs the Rust library that `cargo xtask android` built. It passes the
// properties below; Gradle alone cannot build the app.
plugins {
    id("com.android.application")
}

fun property(name: String): String =
    providers.gradleProperty(name).orNull ?: error("run `cargo xtask android`, which sets $name")

// The Android plugin does not work with every newer Java, so the one that runs
// Gradle is not used to compile. Gradle finds an installed JDK 21 by itself.
java {
    toolchain {
        languageVersion = JavaLanguageVersion.of(21)
    }
}

android {
    namespace = "dev.nerve.android"
    compileSdk = 36

    defaultConfig {
        applicationId = "dev.nerve.android"
        minSdk = 26
        targetSdk = 34
        versionCode = property("nerve.versionCode").toInt()
        versionName = property("nerve.version")
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            // Release: Cut signs with the release key; a local build gets the debug key.
            if (!property("nerve.unsigned").toBoolean())
                signingConfig = signingConfigs.getByName("debug")
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets {
        getByName("main") {
            jniLibs.srcDirs(property("nerve.libs"))
            assets.srcDirs(property("nerve.notices"))
            // The Java halves of gpui-mobile, from the checkout Cargo uses.
            val gpui = File(property("nerve.gpuiMobile"), "src")
            java.srcDir(File(gpui, "android/java"))
            java.srcDir(File(gpui, "packages/clipboard/java"))
        }
    }
}

dependencies {
    implementation("androidx.core:core:1.12.0")
    implementation("androidx.core:core-splashscreen:1.0.1")
    // Reads QR codes without Google's services, which not every phone has.
    implementation("com.journeyapps:zxing-android-embedded:4.3.0")
    implementation("org.rustls:rustls-platform-verifier:${property("nerve.verifier")}")
}
