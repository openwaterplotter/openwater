import java.util.Properties
import javax.inject.Inject

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// The version is the git tag's, as on every platform (docs/dev/releases.md): package-android.ps1
// gives a release's (-PowVersion=x.y.z). Any other build has the latest tag's, with -dev.
val release = (findProperty("owVersion") as String?).orEmpty()
val latest = providers.exec {
    commandLine("git", "describe", "--tags", "--abbrev=0", "--match", "v[0-9]*")
    isIgnoreExitValue = true
}.standardOutput.asText.map { it.trim().removePrefix("v") }
// With no tag at all, the desktop's CMakeLists.txt number: the last release before this
// repository's history begins.
val number = release.ifEmpty { latest.get().ifEmpty { "0.5.0" } }
require(Regex("""\d+\.\d{1,3}\.\d{1,3}""").matches(number)) { "Not a version: $number" }

// The upload key's properties file, outside the repository (package-android.ps1 names it). Without
// it, a release build isn't signed, and can't be uploaded or installed by mistake.
val uploadKey = providers.environmentVariable("OPENWATER_ANDROID_KEY").orNull?.let { path ->
    Properties().apply { file(path).inputStream().use { load(it) } }
}

// MapLibre with our patches (tools/patches/android/series; without them the chart is blank past
// the most detailed chart, issue #44), once tools/build-maplibre-android.ps1 has built it into
// build/maplibre-android. Without it, Maven Central's of the same tag, with the same API: enough
// for the unit tests (CI) and everyday debug builds, never for a release (below).
val mapLibreSeries = rootProject.file("../tools/patches/android/series").readLines()
val mapLibrePatched = mapLibreSeries.first { it.startsWith("version ") }.substringAfter(" ").trim()
val mapLibreStock = mapLibreSeries.first { it.startsWith("tag ") }.substringAfter("android-v").trim()
val mapLibreBuilt = rootProject.file("../build/maplibre-android/org/maplibre/gl/android-sdk/$mapLibrePatched").isDirectory
val mapLibreVersion = if (mapLibreBuilt) mapLibrePatched else mapLibreStock
// Checked before anything is built, so no release file is made without it.
check(mapLibreBuilt || gradle.startParameter.taskNames.none { it.contains("Release") }) {
    "A release needs MapLibre $mapLibrePatched: run tools/build-maplibre-android.ps1 first"
}
if (!mapLibreBuilt) {
    logger.warn("MapLibre $mapLibrePatched not built (tools/build-maplibre-android.ps1): using Maven Central's $mapLibreStock")
}

android {
    namespace = "com.openwaterplotter.chartplotter"
    // Compiled against Android 37.2 (today's Compose needs it); runs on 29 and later.
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    // Its llvm-strip shrinks the native libraries in the APK.
    ndkVersion = "30.0.16248370"

    defaultConfig {
        // The Play Store's, for good. Debug builds have another (below).
        applicationId = "com.openwaterplotter.app"
        // Android 10 and later (Q4).
        minSdk = 29
        targetSdk = 36
        // Higher for each version, as the Play Store needs: 1.2.3 is 1002003.
        versionCode = number.split(".").fold(0) { code, part -> code * 1000 + part.toInt() }
        versionName = if (release.isEmpty()) "$number-dev" else release
        // The core is built for these (coreAndroid below): devices, and the emulator.
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    signingConfigs {
        if (uploadKey != null) create("upload") {
            storeFile = file(uploadKey.getProperty("storeFile"))
            storePassword = uploadKey.getProperty("storePassword")
            keyAlias = uploadKey.getProperty("keyAlias")
            keyPassword = uploadKey.getProperty("keyPassword")
        }
    }

    buildTypes {
        debug {
            manifestPlaceholders["appName"] = "OpenWater Dev"
        }
        release {
            manifestPlaceholders["appName"] = "OpenWater"
            // R8 removes unused code, shortens the rest's names and optimizes it: the Play Store
            // requires it of larger apps (issue #69). It runs only here, so what it breaks shows
            // only in a release build.
            isMinifyEnabled = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("upload")
        }
        // The UI tests' (src/androidTest): a debug build under a package of its own, because a
        // test run installs the app and uninstalls it after, which would take OpenWater Dev's
        // charts, settings and a track being recorded with it.
        create("uitest") {
            initWith(getByName("debug"))
            manifestPlaceholders["appName"] = "OpenWater UI tests"
            matchingFallbacks += "debug"
        }
    }
    testBuildType = "uitest"

    // The licence notices (tools/make-notices.py) are carried as an asset.
    sourceSets.getByName("main").assets.directories.add("../licenses")

    buildFeatures { compose = true }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

// Debug builds, installed from this PC, are an app of their own beside the Store's, under the name
// they've always had, so they still update the ones already installed.
androidComponents {
    onVariants(selector().withBuildType("debug")) {
        it.applicationId.set("com.openwaterplotter.chartplotter")
    }
    onVariants(selector().withBuildType("uitest")) {
        it.applicationId.set("com.openwaterplotter.chartplotter.uitest")
    }
    // Unit tests on debug as well (testDebugUnitTest, as CI runs them): with testBuildType set
    // they'd be made for that type alone.
    beforeVariants(selector().withBuildType("debug")) {
        it.hostTests[com.android.build.api.variant.HostTestBuilder.UNIT_TEST_TYPE]?.enable = true
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2026.11.01")
    implementation(composeBom)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.0")
    // The screen's state kept while Android makes the activity again (Apache-2.0).
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.10.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.10.0")
    // MapLibre Native for Android (BSD-2): the same renderer as the desktop app, with our patches
    // when built (mapLibreVersion above), Maven Central's otherwise.
    implementation("org.maplibre.gl:android-sdk:$mapLibreVersion")
    // UniFFI's Kotlin code calls the core through JNA (Apache-2.0, dual-licensed with LGPL-2.1;
    // used under Apache-2.0).
    implementation("net.java.dev.jna:jna:5.19.1@aar")

    // Unit tests only, not in the app (NFR-MNT-006 exempts test tools): JUnit 4 (EPL-1.0), and
    // org.json (public domain), the real JSONObject in place of android.jar's empty one.
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20250517")
    // JNA's desktop jar (Apache-2.0), so unit tests reach the core built for this machine.
    testImplementation("net.java.dev.jna:jna:5.19.1")

    // UI tests on a device or the emulator, not in the app (Apache-2.0): Compose's test rule,
    // with the empty activity it needs in the test build's manifest, and AndroidX's runner.
    androidTestImplementation(composeBom)
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    "uitestImplementation"("androidx.compose.ui:ui-test-manifest")
}

// ---- The core and what the app carries, made here (docs/dev/android.md) ----
// So a clean clone builds with `./gradlew assembleDebug`, or in Android Studio, on any system: it
// needs Rust with cargo-ndk, the NDK named above, and the map fonts (tools/fetch-fonts.py).
// Everything is written under build/generated, never beside the hand-written code. Cargo decides
// what to rebuild, so its tasks always run.

/** Cargo in the core's workspace: rustup's own copy when the IDE's PATH doesn't have it. */
abstract class CargoTask : DefaultTask() {
    @get:Internal abstract val coreDir: DirectoryProperty
    @get:OutputDirectory abstract val outputDir: DirectoryProperty
    @get:Inject abstract val exec: ExecOperations

    init { outputs.upToDateWhen { false } }

    protected fun cargo(args: List<String>, env: Map<String, String> = emptyMap()) {
        val home = File(System.getProperty("user.home"), ".cargo/bin")
        val cargo = listOf("cargo.exe", "cargo").map { File(home, it) }.firstOrNull { it.isFile }?.path ?: "cargo"
        exec.exec {
            workingDir = coreDir.get().asFile
            commandLine(listOf(cargo) + args)
            environment(env)
        }
    }
}

/**
 * The Kotlin side of the core (UniFFI), read from the core built for this computer: its interface
 * is the Android build's, and the unit tests load that library (below). Needs no NDK.
 */
abstract class CoreBindings : CargoTask() {
    @TaskAction fun run() {
        cargo(listOf("build", "--locked", "-p", "chartcore-uniffi", "--lib"))
        val os = System.getProperty("os.name").lowercase()
        val lib = when {
            os.startsWith("windows") -> "chartcore_uniffi.dll"
            os.startsWith("mac") -> "libchartcore_uniffi.dylib"
            else -> "libchartcore_uniffi.so"
        }
        val out = outputDir.get().asFile
        out.deleteRecursively()
        cargo(listOf("run", "-q", "--locked", "-p", "chartcore-uniffi", "--bin", "uniffi-bindgen", "--",
            "generate", "--library", "target/debug/$lib", "--language", "kotlin", "--no-format", "--out-dir", out.path))
    }
}

/** The core for Android (cargo-ndk, API 29), stripped, one folder per ABI. */
abstract class CoreAndroid : CargoTask() {
    @get:Input abstract val abis: ListProperty<String>
    @get:Internal abstract val ndk: DirectoryProperty

    @TaskAction fun run() {
        cargo(listOf("ndk") + abis.get().flatMap { listOf("-t", it) } +
            listOf("-P", "29", "-o", outputDir.get().asFile.path, "build", "--release", "--locked", "-p", "chartcore-uniffi", "--lib"),
            mapOf("ANDROID_NDK_HOME" to ndk.get().asFile.path))
    }
}

/**
 * The map fonts, only glyph ranges below U+3000 (Latin, Greek, Cyrillic, Arabic, Hebrew, symbols:
 * NOAA's charts need no more), as the desktop packages do; and the built-in world map
 * (style/basemap), shown where there are no charts.
 */
abstract class MapAssets : DefaultTask() {
    @get:Internal abstract val fonts: DirectoryProperty
    @get:Internal abstract val basemap: DirectoryProperty
    @get:OutputDirectory abstract val outputDir: DirectoryProperty
    @get:Inject abstract val files: FileSystemOperations

    init { outputs.upToDateWhen { false } }

    @TaskAction fun run() {
        val glyphs = fonts.get().asFile
        if (!File(glyphs, "Noto Sans Regular").isDirectory) {
            throw GradleException("No map fonts in $glyphs: python tools/fetch-fonts.py fetches them.")
        }
        files.sync {
            from(glyphs) {
                include { it.isDirectory || (it.name.substringBefore('-').toIntOrNull() ?: Int.MAX_VALUE) < 0x3000 }
                into("fonts")
            }
            from(basemap) {
                include("*.geojson")
                into("basemap")
            }
            into(outputDir)
        }
    }
}

val repo = rootProject.layout.projectDirectory.dir("..")
val generated = layout.buildDirectory.dir("generated/core")
val coreBindings = tasks.register<CoreBindings>("coreBindings") {
    coreDir.set(repo.dir("core"))
    outputDir.set(generated.map { it.dir("kotlin") })
}
// Devices only, unless asked for more: -PowAbis=arm64-v8a,x86_64 adds the emulator's.
val coreAndroid = tasks.register<CoreAndroid>("coreAndroid") {
    coreDir.set(repo.dir("core"))
    abis.set((findProperty("owAbis") as String? ?: "arm64-v8a").split(',').map { it.trim() })
    ndk.set(androidComponents.sdkComponents.ndkDirectory)
    outputDir.set(generated.map { it.dir("jniLibs") })
}
val mapAssets = tasks.register<MapAssets>("mapAssets") {
    fonts.set(repo.dir("testdata/downloads/fonts"))
    basemap.set(repo.dir("style/basemap"))
    outputDir.set(generated.map { it.dir("assets") })
}
androidComponents {
    onVariants { variant ->
        variant.sources.kotlin?.addGeneratedSourceDirectory(coreBindings, CoreBindings::outputDir)
        variant.sources.jniLibs?.addGeneratedSourceDirectory(coreAndroid, CoreAndroid::outputDir)
        variant.sources.assets?.addGeneratedSourceDirectory(mapAssets, MapAssets::outputDir)
    }
}
// Older builds wrote these into src/main; with them there as well, the classes would be there twice.
listOf("src/main/java/uniffi", "src/main/jniLibs", "src/main/assets").map(::file).filter { it.exists() }.let { old ->
    if (old.isNotEmpty()) throw GradleException("Delete ${old.joinToString()}: generated by an older build, now made under build/generated.")
}

// Unit tests call the core (its numbers in the user's units) built for this machine, which
// coreBindings builds.
tasks.withType<Test>().configureEach {
    systemProperty("jna.library.path", repo.dir("core/target/debug").asFile.absolutePath)
    // SettingKeysTest reads the app's sources, wherever the tests run from.
    systemProperty("app.sources", file("src/main/java/com/openwaterplotter/chartplotter").absolutePath)
}
