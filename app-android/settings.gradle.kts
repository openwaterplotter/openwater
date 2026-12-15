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
        google()
        mavenCentral()
    }
}

rootProject.name = "OpenWater"
include(":app")
