plugins {
    id("com.android.application")
}

// The app is the one at this address, on the whole screen: it works on Android
// as on any phone, and it is up to date without installing it again.
val site = "app.xero.lol"

android {
    namespace = "net.xerohost.fogat"
    compileSdk = 36

    defaultConfig {
        applicationId = "net.xerohost.fogat"
        minSdk = 24
        targetSdk = 36
        versionCode = 3
        versionName = "0.2.1"
        manifestPlaceholders["site"] = site
        resValue("string", "site_url", "https://$site/")
        // Proves to the site that the app is ours; the site says the same back.
        resValue(
            "string",
            "asset_statements",
            """[{\"relation\":[\"delegate_permission/common.handle_all_urls\"],\"target\":{\"namespace\":\"web\",\"site\":\"https://$site\"}}]""",
        )
    }

    // The app's icons, the same for everybody.
    sourceSets["main"].res.directories.add("../../../assets/android/res")

    buildFeatures {
        resValues = true
    }

    buildTypes {
        release {
            // Signed afterwards, where the key is: it never leaves that computer.
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    // Apache-2.0, compatible with GPL-3.0.
    implementation("com.google.androidbrowserhelper:androidbrowserhelper:2.8.0")
}
