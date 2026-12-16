// The Android app (ADR-0002): Kotlin + Jetpack Compose + MapLibre Android, reaching the Rust core
// through UniFFI (core/chartcore-uniffi), which app/build.gradle.kts builds.
pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        // MapLibre with our patches, when tools/build-maplibre-android.ps1 has built it
        // (app/build.gradle.kts says when it's used).
        val mapLibre = file("../build/maplibre-android")
        if (mapLibre.isDirectory) {
            maven {
                url = uri(mapLibre)
                content { includeGroup("org.maplibre.gl") }
            }
        }
        google()
        mavenCentral()
    }
}

rootProject.name = "OpenWater"
include(":app")
