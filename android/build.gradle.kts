import com.github.jk1.license.LicenseReportExtension
import com.github.jk1.license.render.ReportRenderer
import com.github.jk1.license.render.TextReportRenderer
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

buildscript {
    dependencies {
        classpath(libs.android.gradlePlugin)
        classpath(libs.kotlin.gradlePlugin)
    }
}

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.ksp)
    alias(libs.plugins.dependencyLicenseReport)
    alias(libs.plugins.compose.compiler)
}

val ocr = providers.gradleProperty("desklink.ocr").map(String::toBoolean).getOrElse(false)
val licenseResDir = "$projectDir/build/dependency-license-res"

fun releaseSigningValue(name: String): String? =
    (providers.gradleProperty(name).orNull ?: providers.environmentVariable(name).orNull)
        ?.takeIf { it.isNotBlank() }

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_11
    }
}

android {
    namespace = "org.desklink.mobile"
    compileSdk = 37
    defaultConfig {
        applicationId = "org.desklink.mobile"
        minSdk = 24
        targetSdk = 36
        // versionCode is independent of versionName and only ever goes up: the first build was numbered
        // 2.0.0 / 20000, so the product version 0.3.0 (the first public beta) is 20300 and the next
        // beta or stable upload takes 20302 (20301 went to Play), 20400, ... (never lower). Each upload needs a higher code.
        versionCode = 20302
        versionName = "0.3.0"
        // English only on purpose: the new strings (strings_ui, everything, guide: ~1260 keys) have no translations, so the
        // generated per-app language list (generateLocaleConfig) offers English alone rather than a mostly-English "German".
        // The old values-xx folders stay in the source for a later translation pass (docs/IMPROVEMENTS.md).
        resConfigs("en")
        // The DeskLink relay (docs/RELAY.md): the deployed relay's wss://<host>/v1
        // from the DESKLINK_RELAY_URL Gradle property or environment variable.
        // There is no setting for it: without DESKLINK_RELAY_URL the app has no relay and never looks one up.
        val relayUrl = releaseSigningValue("DESKLINK_RELAY_URL") ?: ""
        buildConfigField("String", "DEFAULT_RELAY_URL", "\"${relayUrl.replace("\\", "\\\\").replace("\"", "\\\"")}\"")
        // The only control for everything off the LAN (docs/RELAY.md): the relay connection, its TURN and
        // relay-bootstrapped WebRTC. No setting or row turns them on or off; on, they are simply used. 0.3 ships LAN-only:
        // false in every build type (defaultConfig covers debug and release). Set true to bring the relay back (desktop:
        // RELAY_ENABLED in relay_link/mod.rs). Relay prefs stored by earlier builds are kept and never read.
        buildConfigField("boolean", "RELAY_ENABLED", "false")
        // The update check (docs/UPDATES.md 3.6): the signed manifest's address from DESKLINK_UPDATE_URL (Gradle property or
        // environment), like the relay's. Empty = the update system is inert: no check, no popup, no network. Release builds have
        // no runtime override; a debug build can be pointed at a local test server (UpdateStore.debugUrl).
        val updateUrl = releaseSigningValue("DESKLINK_UPDATE_URL") ?: ""
        buildConfigField("String", "DEFAULT_UPDATE_URL", "\"${updateUrl.replace("\\", "\\\\").replace("\"", "\\\"")}\"")
        proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
    }
    buildFeatures {
        viewBinding = true
        compose = true
        buildConfig = true
    }

    sourceSets.getByName("main") {
        res.directories += licenseResDir
        // Text recognition (Insert -> Copy Text) is built but switched off: -Pdesklink.ocr=true brings back ML Kit
        // (about +18 MB, Google's proprietary licence; F-Droid will not take it). Off, a stub answers "not available".
        kotlin.directories += if (ocr) "src/ocr/java" else "src/noocr/java"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_11
        targetCompatibility = JavaVersion.VERSION_11

        // Flag to enable support for the new language APIs
        isCoreLibraryDesugaringEnabled = true
    }

    androidResources {
        generateLocaleConfig = true
    }

    testOptions {
        unitTests {
            // The app's own resources, so a Robolectric test (and the screenshot harness) can read its strings and drawables.
            isIncludeAndroidResources = true
            // Robolectric and the screenshot harness keep the default 512 MB test JVM near its limit; the whole suite ran it out of memory.
            all {
                it.maxHeapSize = "2g"
                // A fresh test JVM every 300 classes: Robolectric grows native memory across the suite (3.5 GB RSS by the end), which a 15 GB machine's earlyoom killed mid-run.
                it.setForkEvery(300)
                // -Ddesklink.shots=<dir>: where the screenshot harness writes (it reads the property in the test JVM).
                System.getProperty("desklink.shots")?.let { dir -> it.systemProperty("desklink.shots", dir) }
                // -ProbolectricRepoUrl=<maven mirror>: where Robolectric downloads its Android jars (CI's second try uses Google's mirror
                // of Maven Central when GitHub's runners are refused by repo1.maven.org).
                providers.gradleProperty("robolectricRepoUrl").orNull?.let { url -> it.systemProperty("robolectric.dependency.repo.url", url) }
            }
        }
    }

    packaging {
        resources {
            merges += listOf("META-INF/DEPENDENCIES", "META-INF/LICENSE", "META-INF/NOTICE")
            // BouncyCastle data files read only by classes DeskLink never uses (Picnic post-quantum signatures, the
            // PKIX certificate path reviewer): 1.2 MB of the release APK. Only certificate building is used.
            excludes += listOf("org/bouncycastle/pqc/**", "org/bouncycastle/x509/CertPathReviewerMessages*", "org/bouncycastle/pkix/CertPathReviewerMessages*")
        }
        jniLibs {
            // Termux's PTY JNI library. Unused: the terminal runs on the desktop, only the
            // emulator/renderer classes are used. It is also not built for 16 KB pages.
            excludes += "**/libtermux.so"
        }
    }
    signingConfigs {
        getByName("debug") {
            storeFile = file("debug.keystore")
            storePassword = "android"
            keyAlias = "androiddebugkey"
            keyPassword = "android"
        }
        // The upload key (docs/RELEASE.md). Never in the repository: read from a
        // Gradle property (~/.gradle/gradle.properties or -P) or the environment.
        // Without it the release build is unsigned, which is what F-Droid builds.
        val uploadKeystore = releaseSigningValue("DESKLINK_UPLOAD_KEYSTORE")
        if (uploadKeystore != null) {
            create("release") {
                storeFile = file(uploadKeystore)
                storePassword = releaseSigningValue("DESKLINK_UPLOAD_KEYSTORE_PASSWORD")
                keyAlias = releaseSigningValue("DESKLINK_UPLOAD_KEY_ALIAS")
                keyPassword = releaseSigningValue("DESKLINK_UPLOAD_KEY_PASSWORD")
            }
        }
    }
    buildTypes {
        getByName("debug") {
            isMinifyEnabled = false
            isShrinkResources = false
            signingConfig = signingConfigs.getByName("debug")
            applicationIdSuffix = ".debug"
            versionNameSuffix = "-debug"
        }
        getByName("release") {
            isMinifyEnabled = true
            isShrinkResources = true
            signingConfig = signingConfigs.findByName("release")
            // Release builds check the project's update address unless DESKLINK_UPDATE_URL names another; "off" leaves the
            // check inert. Debug builds (defaultConfig) stay inert unless given one.
            val releaseUpdateUrl = releaseSigningValue("DESKLINK_UPDATE_URL")?.ifBlank { null } ?: "https://desklink-updates.web.app/latest.json"
            val bakedUpdateUrl = if (releaseUpdateUrl == "off") "" else releaseUpdateUrl
            buildConfigField("String", "DEFAULT_UPDATE_URL", "\"${bakedUpdateUrl.replace("\\", "\\\\").replace("\"", "\\\"")}\"")
            // Phones are ARM: the x86 builds of libwebrtc and ML Kit (about 36 MB) are for emulators, which use debug builds.
            // (-PallAbis builds every ABI, to measure.)
            if (!providers.gradleProperty("allAbis").isPresent) ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a") }
        }
    }
    lint {
        // Lint fails the build on any NEW error; what already exists is in lint-baseline.xml (regenerate it only by
        // fixing issues: delete the file and run lintDebug once, then review the diff). Warnings never fail it.
        abortOnError = true
        warningsAsErrors = false
        checkReleaseBuilds = false
        baseline = file("lint-baseline.xml")
    }
}

// The plugin index is generated for the main sources. Generated again for the unit tests it would be empty, and (same
// name) would hide the real one, so tests would see no plugins at all.
tasks.matching { it.name.startsWith("kspDebugUnitTest") || it.name.startsWith("kspReleaseUnitTest") }.configureEach { enabled = false }

ksp {
    arg("com.albertvaka.classindexksp.annotations", "org.desklink.mobile.plugins.PluginFactory.LoadablePlugin")
}

dependencies {
    coreLibraryDesugaring(libs.android.desugarJdkLibsNio)

    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.material.icons)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.biometric)
    implementation(libs.androidx.constraintlayout.compose)

    implementation(libs.androidx.compose.ui.tooling.preview)
    debugImplementation(libs.androidx.compose.ui.tooling)

    implementation(libs.androidx.media)
    implementation(libs.androidx.appcompat)
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.core.splashscreen)
    // Installs src/main/baseline-prof.txt (the cold-start path, compiled ahead of time) on a sideloaded or F-Droid install too.
    implementation(libs.androidx.profileinstaller)
    implementation(libs.androidx.preference.ktx)
    implementation(libs.androidx.recyclerview)
    implementation(libs.androidx.documentfile)
    implementation(libs.androidx.lifecycle.viewmodel.ktx)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.androidx.lifecycle.process) // ProcessLifecycleOwner (it came with the unused lifecycle-extensions)
    implementation(libs.androidx.lifecycle.common.java8)
    implementation(libs.google.android.material)
    implementation(libs.disklrucache) //For caching album art bitmaps. FIXME: Not updated in 10+ years. Replace with Kache.
    implementation(libs.slf4j.api)
    implementation(libs.slf4j.handroid)

    implementation(libs.bcpkix.jdk18on) //For SSL certificate generation

    ksp(libs.classindexksp)

    implementation(libs.commons.io)
    implementation(libs.commons.collections4)
    implementation(libs.commons.lang3)

    implementation(libs.okhttp)
    implementation(libs.zxing.android.embedded) { isTransitive = false }
    implementation(libs.zxing.core)
    implementation(libs.webrtc)
    // F3: on-device OCR, model bundled. Only with -Pdesklink.ocr=true (see gradle.properties).
    if (ocr) implementation(libs.mlkit.text.recognition)

    // Terminal emulation (Apache-2.0). Only the emulator core and TerminalRenderer are
    // used: there is no local PTY, output comes from the desktop over WebRTC.
    implementation(libs.termux.terminal.emulator)
    implementation(libs.termux.terminal.view)

    // Kotlin
    implementation(libs.kotlin.stdlib.jdk8)
    implementation(libs.kotlinx.coroutines.core)
    implementation(libs.kotlinx.coroutines.android)

    // Testing
    testImplementation(libs.junit)
    testImplementation(libs.mockk)
    testImplementation(libs.slf4j.simple) // do not try to use the Android logger backend in tests
    testImplementation(libs.jsonassert)
    testImplementation(libs.robolectric)
    // The screenshot harness: Compose rendered by Robolectric (debug and test only).
    testImplementation(libs.androidx.compose.ui.test.junit4)
    debugImplementation(libs.androidx.compose.ui.test.manifest)
    testImplementation(libs.androidx.junit)
}

licenseReport {
    configurations = LicenseReportExtension.ALL
    renderers = arrayOf<ReportRenderer>(TextReportRenderer())
}

tasks.named("generateLicenseReport") {
    val outputFile = file("$licenseResDir/raw/license")
    val inputFiles = files(
        layout.projectDirectory.file("COPYING"),
        layout.buildDirectory.file("reports/dependency-license/THIRD-PARTY-NOTICES.txt")
    )
    outputs.file(outputFile)
    doLast {
        outputFile.apply {
            parentFile.mkdirs()
            writeText(inputFiles.joinToString(separator = "\n") { it.readText() })
        }
    }
}

tasks.named("preBuild") {
    dependsOn("generateLicenseReport")
}

// A release APK that lacks a class native code looks up by name aborts at the first WebRTC use (F-QA-2: R8 removed
// org.jni_zero.JniInit). assembleRelease and bundleRelease (the AAB uploaded to Play) check their dex for the list in
// release-required-classes.txt (scripts/check-release-dex.sh); a missing class fails the build.
val checkReleaseDex = tasks.register<Exec>("checkReleaseDex") {
    commandLine("sh", "scripts/check-release-dex.sh", "--apk")
}
val checkReleaseBundleDex = tasks.register<Exec>("checkReleaseBundleDex") {
    commandLine("sh", "scripts/check-release-dex.sh", "--aab")
}
tasks.matching { it.name == "assembleRelease" }.configureEach { finalizedBy(checkReleaseDex) }
tasks.matching { it.name == "bundleRelease" }.configureEach { finalizedBy(checkReleaseBundleDex) }
