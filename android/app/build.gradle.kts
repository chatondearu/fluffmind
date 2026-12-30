plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val coreVersion = Regex("(?m)^version = \"(.+)\"")
    .find(rootProject.file("../crates/fluffmind-server/Cargo.toml").readText())!!.groupValues[1]

// The web app's own icon, one copy in the repository.
val launcherIcon = tasks.register<Copy>("launcherIcon") {
    from(rootProject.file("../apps/web/public/icon-192.png")) { rename { "ic_launcher.png" } }
    into(layout.buildDirectory.dir("generated/icon/mipmap-xxxhdpi"))
}

android {
    namespace = "io.github.chatondearu.fluffmind"
    compileSdk = 36
    // Pinned in gradle.properties, which build-rust.sh reads too. r28 and later align for
    // 16 KB pages.
    ndkVersion = providers.gradleProperty("fluffmind.ndkVersion").get()

    defaultConfig {
        applicationId = "io.github.chatondearu.fluffmind"
        // Android 11: WindowInsets types, so no AndroidX dependency.
        minSdk = 30
        targetSdk = 36
        versionCode = 1
        versionName = coreVersion
    }

    buildFeatures { buildConfig = true }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets["main"].res.srcDir(layout.buildDirectory.dir("generated/icon"))
}

kotlin {
    compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) }
}

tasks.named("preBuild") { dependsOn(launcherIcon) }
