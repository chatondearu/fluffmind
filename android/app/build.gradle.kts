plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val coreVersion = Regex("(?m)^version = \"(.+)\"")
    .find(rootProject.file("../crates/fluffmind-server/Cargo.toml").readText())!!.groupValues[1]

// The Kotlin half of the certificate verifier: the version the Rust lock names, never another.
val verifierVersion = Regex("name = \"rustls-platform-verifier-android\"\\s+version = \"(.+)\"")
    .find(rootProject.file("rust/Cargo.lock").readText())!!.groupValues[1]

// PRD-055 O21, the same for the Play bundle and the APK of one version.
val coreVersionCode = providers.exec {
    commandLine("bash", rootProject.file("version-code.sh").path, coreVersion)
}.standardOutput.asText.get().trim().toInt()

// The web app's own icon, one copy in the repository.
val launcherIcon = tasks.register<Copy>("launcherIcon") {
    from(rootProject.file("../apps/web/public/icon-192.png")) { rename { "ic_launcher.png" } }
    into(layout.buildDirectory.dir("generated/icon/mipmap-xxxhdpi"))
}

android {
    namespace = "net.neomatix.fluffmind"
    compileSdk = 36
    // Pinned in gradle.properties, which build-rust.sh reads too. r28 and later align for
    // 16 KB pages.
    ndkVersion = providers.gradleProperty("fluffmind.ndkVersion").get()

    defaultConfig {
        applicationId = "net.neomatix.fluffmind"
        // Android 11: WindowInsets types, so no AndroidX dependency.
        minSdk = 30
        targetSdk = 36
        versionCode = coreVersionCode
        versionName = coreVersion
        // PRD-055 O15: phones, and x86_64 emulators.
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }

    buildFeatures { buildConfig = true }

    buildTypes {
        release {
            isMinifyEnabled = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
        // The release build as the emulator tests can drive it (DevTools, `run-as`): same
        // R8 pass, signed with the debug key, debuggable by its own manifest
        // (src/minified). Never published.
        create("minified") {
            initWith(getByName("release"))
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    // For e2e/backup.mjs only: `minified` without its backup rules.
    if (providers.gradleProperty("fluffmind.testNoExtractionRules").isPresent) {
        sourceSets.getByName("minified").res.srcDir("src/noRules/res")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets["main"].res.srcDir(layout.buildDirectory.dir("generated/icon"))
}

// For the upgrade test only (e2e/upgrade.mjs): the next version code, on `minified` alone.
androidComponents {
    onVariants(selector().withBuildType("minified")) { variant ->
        if (providers.gradleProperty("fluffmind.testNextVersionCode").isPresent) {
            variant.outputs.forEach { it.versionCode.set(coreVersionCode + 1) }
        }
    }
}

kotlin {
    compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) }
}

dependencies {
    implementation("org.rustls:rustls-platform-verifier:$verifierVersion")
}

tasks.named("preBuild") { dependsOn(launcherIcon) }
