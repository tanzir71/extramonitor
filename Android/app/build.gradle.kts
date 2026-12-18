import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val versionPropsFile = rootProject.layout.projectDirectory.file("version.properties")
val versionPropsText = providers.fileContents(versionPropsFile).asText.orNull
    ?: error("Missing ${versionPropsFile.asFile.path}")
val versionProps = Properties().apply {
    versionPropsText.reader().use { load(it) }
}
val trackedVersionName = versionProps.getProperty("versionName")?.trim()
    ?.takeIf { it.isNotEmpty() } ?: "1.0.0"
val trackedVersionCode = versionProps.getProperty("versionCode")?.trim()?.toIntOrNull()
    ?.takeIf { it > 0 } ?: 1

android {
    namespace = "app.opendisplay.android"
    compileSdk = 36

    defaultConfig {
        applicationId = "io.github.tanzir71.extramonitor"
        minSdk = 26
        targetSdk = 36
        versionCode = trackedVersionCode
        versionName = trackedVersionName
    }

    val keystorePath = (findProperty("extramonitorKeystore") as String?)?.trim()
    val keystorePass = (findProperty("extramonitorKeystorePassword") as String?)?.trim()
    val keyAliasName = (findProperty("extramonitorKeyAlias") as String?)?.trim() ?: "extramonitor"
    val keyPass = (findProperty("extramonitorKeyPassword") as String?)?.trim() ?: keystorePass

    if (!keystorePath.isNullOrEmpty() && !keystorePass.isNullOrEmpty()) {
        signingConfigs {
            create("release") {
                storeFile = file(keystorePath)
                storePassword = keystorePass
                keyAlias = keyAliasName
                keyPassword = keyPass
            }
        }
    }

    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
            resValue("string", "app_name", "ExtraMonitor Dev")
        }
        release {
            isMinifyEnabled = false
            resValue("string", "app_name", "ExtraMonitor")
            if (!keystorePath.isNullOrEmpty() && !keystorePass.isNullOrEmpty()) {
                signingConfig = signingConfigs.getByName("release")
            }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions {
        jvmTarget = "17"
    }
    testOptions {
        unitTests.isReturnDefaultValues = true
    }
}

dependencies {
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.preference:preference:1.2.1")

    // QR scanning (Apache-2.0, no Play Services, no ML Kit)
    val camerax = "1.4.1"
    implementation("androidx.camera:camera-core:$camerax")
    implementation("androidx.camera:camera-camera2:$camerax")
    implementation("androidx.camera:camera-lifecycle:$camerax")
    implementation("androidx.camera:camera-view:$camerax")
    implementation("com.google.zxing:core:3.5.3")

    // TLS 1.3 on Android 8 and 9 (Apache-2.0)
    implementation("org.conscrypt:conscrypt-android:2.5.3")

    testImplementation("org.json:json:20240303")
    testImplementation("junit:junit:4.13.2")
}
