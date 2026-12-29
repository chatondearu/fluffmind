plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val coreVersion = Regex("(?m)^version = \"(.+)\"")
    .find(rootProject.file("../../crates/fluffmind-server/Cargo.toml").readText())!!.groupValues[1]

// The web app's own icon, one copy in the repository.
val launcherIcon = tasks.register<Copy>("launcherIcon") {
    from(rootProject.file("../../apps/web/public/icon-192.png")) { rename { "ic_launcher.png" } }
    into(layout.buildDirectory.dir("generated/icon/mipmap-xxxhdpi"))
}

android {
    namespace = "io.github.chatondearu.fluffmind"
    compileSdk = 35

    defaultConfig {
        applicationId = "io.github.chatondearu.fluffmind"
        // Android 11: WindowInsets types, so no AndroidX dependency.
        minSdk = 30
        targetSdk = 35
        versionCode = 1
        versionName = "$coreVersion-prototype"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }

    sourceSets["main"].res.srcDir(layout.buildDirectory.dir("generated/icon"))
}

tasks.named("preBuild") { dependsOn(launcherIcon) }
