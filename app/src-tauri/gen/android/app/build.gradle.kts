import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

// Écrit par outils/android.py, qui construit aussi le code Rust et le pose dans src/main/jniLibs.
val version = Properties().apply { file("tauri.properties").takeIf { it.exists() }?.inputStream()?.use { load(it) } }

android {
    compileSdk = 36
    buildToolsVersion = "37.0.0"
    namespace = "app.declined.messenger"
    defaultConfig {
        applicationId = "app.declined.messenger"
        minSdk = 29 // Android 10
        targetSdk = 36
        versionCode = version.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = version.getProperty("tauri.android.versionName", "1.0")
        resourceConfigurations += listOf("fr", "en")
    }
    // La clé n'est jamais dans le dépôt : son chemin et ses mots de passe viennent de publier_android.ps1.
    val key: String? = System.getenv("DECLINED_KEYSTORE")
    signingConfigs {
        if (key != null) create("publication") {
            storeFile = file(key)
            storePassword = System.getenv("DECLINED_KEYSTORE_PASS")
            keyAlias = System.getenv("DECLINED_KEY_ALIAS")
            keyPassword = System.getenv("DECLINED_KEY_PASS") ?: System.getenv("DECLINED_KEYSTORE_PASS")
            enableV1Signing = false
            enableV2Signing = true
            enableV3Signing = true
        }
    }
    buildTypes {
        getByName("debug") {
            isMinifyEnabled = false
        }
        getByName("release") {
            isMinifyEnabled = true
            isShrinkResources = true
            signingConfig = signingConfigs.findByName("publication") ?: signingConfigs.getByName("debug")
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                *fileTree(".") {
                    include("**/*.pro")
                    exclude("build/**")
                }.files.toTypedArray(),
            )
        }
    }
    // Le code Rust reste un vrai fichier, identique à celui qui a été signé : son empreinte est la preuve de version,
    // et le programme de l'équipe Tor ne peut être lancé que de là.
    packaging {
        jniLibs.useLegacyPackaging = true
        jniLibs.keepDebugSymbols += "**/*.so"
        resources.excludes += listOf("META-INF/*.version", "META-INF/**/LICENSE*", "kotlin/**", "DebugProbesKt.bin")
    }
    // Rien sur la machine qui compile, ni liste chiffrée pour Google.
    dependenciesInfo {
        includeInApk = false
        includeInBundle = false
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        buildConfig = true
    }
    lint {
        checkReleaseBuilds = false // hors ligne et sur un PC partagé : lancé à la main (`gradlew lint`)
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_17
    }
}

dependencies {
    // Aucun service de Google (Play, Firebase) : seulement les bibliothèques de base d'Android.
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
}

apply(from = file("tauri.build.gradle.kts"))
