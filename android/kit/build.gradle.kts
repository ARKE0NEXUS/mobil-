plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "io.github.arke0nexus.mobil.kit"
    compileSdk = 36
    defaultConfig.minSdk = 29
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures.compose = true
}

dependencies {
    api(platform("androidx.compose:compose-bom:2026.01.01"))
    api("androidx.compose.material3:material3")
    api("androidx.compose.ui:ui")
    api("androidx.activity:activity-compose:1.12.4")
    api("androidx.core:core-ktx:1.17.0")
}
