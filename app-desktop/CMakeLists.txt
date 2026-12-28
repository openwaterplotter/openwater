# ChartPlotter desktop app: Qt 6 Quick/QML + MapLibre Native Qt (ADR-0002), for the Pi and the
# F10R (eglfs, no desktop), Windows and Linux. The QML shell over the Rust core (chartcore-ffi),
# which it builds through Corrosion.
#
# Windows: tools\build-desktop.ps1     Pi: tools/build-desktop-pi.sh (WSL cross-build)
cmake_minimum_required(VERSION 3.22)
# A release's version comes from its git tag: you tag the head of main
# (tools/tag-release.ps1), and the build scripts pass the number as OPENWATER_VERSION; the About
# page, the Windows Store package (x.y.z.0, the Store reserves the last part) and the Raspberry Pi
# .deb (x.y.z) all carry it. Without one it is a development build, shown as "<latest tag>-dev".
# The number here is the last version released before this repository's history begins: a
# checkout with no tags shows it (with -dev), the same as Android's
# (app-android/app/build.gradle.kts), the packaging scripts fall back to it, and
# tools/tag-release.ps1 tags nothing at or below it. It needn't be raised.
project(ChartPlotter VERSION 0.5.0 LANGUAGES CXX)
# git is asked about this repository only. safe.directory: a WSL build reads a tree owned by
# Windows' user, which git otherwise refuses.
get_filename_component(REPO_ROOT "${CMAKE_CURRENT_SOURCE_DIR}/.." ABSOLUTE)
set(OPENWATER_VERSION "" CACHE STRING "The release's version, from its tag (empty: a development build)")
if(OPENWATER_VERSION)
    set(APP_VERSION "${OPENWATER_VERSION}")
else()
    set(APP_VERSION "${PROJECT_VERSION}-dev")
    # The nearest version tag behind this commit, of any platform (v0.1.7, pi-v0.1.7, windows-v0.1.7.0).
    find_package(Git QUIET)
    if(GIT_FOUND)
        execute_process(COMMAND "${GIT_EXECUTABLE}" -c "safe.directory=${REPO_ROOT}" -C "${REPO_ROOT}"
                                describe --tags --abbrev=0 --match "*v[0-9]*"
                        OUTPUT_VARIABLE last_tag OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
        if(last_tag MATCHES "v([0-9]+\\.[0-9]+\\.[0-9]+)")
            set(APP_VERSION "${CMAKE_MATCH_1}-dev")
        endif()
    endif()
endif()

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

find_package(Qt6 6.8 REQUIRED COMPONENTS Quick Network)
qt_standard_project_setup(REQUIRES 6.8)

# Only the BSD-2-Clause parts of MapLibre Native Qt: Core and the Quick map item
# (NFR-MNT-006). Built by tools/build-maplibre-qt.ps1 or tools/build-desktop-pi.sh.
find_package(QMapLibre COMPONENTS Core Quick REQUIRED)

# The Rust core, through cxx (ADR-0002). Corrosion (MIT) runs cargo as part of this build,
# for the right target (also when cross-compiling for the Pi), and runs cxx's code
# generator to make the C++ header for core/chartcore-ffi/src/lib.rs.
include(FetchContent)
FetchContent_Declare(Corrosion
    GIT_REPOSITORY https://github.com/corrosion-rs/corrosion.git
    # v0.6.1, by its commit: a tag can be moved.
    GIT_TAG 1499b14e4906a2890f5cee1547c8848db261753d
)
FetchContent_MakeAvailable(Corrosion)
corrosion_import_crate(
    MANIFEST_PATH "${CMAKE_CURRENT_SOURCE_DIR}/../core/Cargo.toml"
    CRATES chartcore-ffi
    PROFILE release
)
# Generates chartcore_cxx/lib.h and links the Rust static library.
corrosion_add_cxxbridge(chartcore_cxx CRATE chartcore_ffi FILES lib.rs)

qt_add_executable(chartplotter
    src/main.cpp
    src/app_options.cpp
    src/app_options.h
    src/start_failure.cpp
    src/start_failure.h
    src/test_input.cpp
    src/test_input.h
    src/window_place.cpp
    src/window_place.h
    src/run_files.cpp
    src/run_files.h
    src/alarm_sound.cpp
    src/alarm_sound.h
    src/alarm_notice.cpp
    src/alarm_notice.h
    src/chart_styles.cpp
    src/chart_styles.h
    src/chart_styles_parts.h
    src/map_icons.cpp
    src/wind_colors.cpp
    src/core_bridge.cpp
    src/core_bridge.h
    src/rust_text.h
    src/frame_counter.cpp
    src/frame_counter.h
    src/screen_turn.cpp
    src/screen_turn.h
    src/single_instance.cpp
    src/single_instance.h
)

# Theme.qml is one object for the whole app (day/dusk/night colours).
set_source_files_properties(qml/Theme.qml PROPERTIES QT_QML_SINGLETON_TYPE TRUE)
qt_add_qml_module(chartplotter
    URI ChartPlotter
    VERSION 1.0
    QML_FILES qml/Main.qml qml/ChartView.qml qml/MapButton.qml qml/AddMark.qml qml/HazardMark.qml qml/ChartManager.qml qml/FilePicker.qml qml/NavRail.qml qml/SettingsPage.qml qml/SignalBars.qml qml/StoragePage.qml qml/TimeBar.qml qml/DashboardPage.qml qml/NumberTile.qml qml/WindTile.qml qml/WindArt.js qml/DirectionTile.qml qml/DirArt.js qml/BarsTile.qml qml/PositionTile.qml qml/TideTile.qml qml/EngineTile.qml qml/BatteryTile.qml qml/AnchorTile.qml qml/AnchorAdjust.qml qml/ClockTile.qml qml/SunTile.qml qml/SunPathTile.qml qml/DayNightTile.qml qml/MoonTile.qml qml/WelcomeTile.qml qml/PlotterTile.qml qml/TextTile.qml qml/ImageTile.qml qml/PictureFrame.qml qml/PicturePicker.qml qml/CurrentTile.qml qml/TideTimesTile.qml qml/TimerTile.qml qml/EtaTile.qml qml/FollowTile.qml qml/MobTile.qml qml/MobCard.qml qml/MobBanner.qml qml/LifeRing.qml qml/TilePreview.qml qml/ChartPartPicture.qml qml/DarkPicture.qml qml/EngineArt.js qml/DashLayout.js qml/Strip.js qml/Mercator.js qml/Times.js qml/CurrentArrows.js qml/GaugeTile.qml qml/GraphTile.qml qml/CompassTile.qml qml/FirstRun.qml qml/StripFlag.qml qml/StripPoint.qml qml/DialogButton.qml qml/BoatWifiAsk.qml qml/TrackChip.qml qml/TrackSaved.qml qml/MeteredAsk.qml qml/NoticeChip.qml qml/TouchTargets.qml qml/TestHooks.qml qml/KeyboardButton.qml qml/TideGraph.qml qml/CurrentGraph.qml qml/WindKey.qml qml/TapCard.qml qml/ShipSection.qml qml/RouteSettings.qml qml/SuggestDialog.qml qml/SuggestCard.qml qml/RouteBarButton.qml qml/RouteBar.qml qml/NoPosition.qml qml/ChartJobChip.qml qml/Bench.qml qml/StripCard.qml qml/StripChooser.qml qml/LayersCard.qml qml/MarkerDrop.qml qml/RouteName.qml qml/AheadCard.qml qml/AheadCharts.qml qml/AlarmCard.qml qml/ChartBanner.qml qml/ChartOffer.qml qml/WordsAndButtons.qml qml/WatchList.qml
              qml/SheetDialog.qml qml/AppButton.qml qml/AppSwitch.qml qml/Note.qml qml/BarButton.qml qml/SwitchRow.qml qml/PictureFraming.qml qml/AlignChoice.qml qml/StyleSlider.qml qml/StyleChoice.qml qml/LevelField.qml qml/SignalKPath.qml qml/SourceIcon.qml qml/SourceLine.qml qml/PictureChoices.qml qml/StylePicture.qml qml/ZonePicker.qml qml/AddTileSheet.qml qml/ValueChooser.qml qml/DashStyleSheet.qml qml/TileSetupSheet.qml qml/BarsSheet.qml qml/BarEditSheet.qml qml/ChartTileSheet.qml qml/DashTiles.qml
              qml/OnScreenKeyboard.qml
              qml/Theme.qml
)

# The OpenStreetMap test style for --bench, baked in. The app fills in where the data lives at
# start-up.
qt_add_resources(chartplotter "styles"
    PREFIX "/styles"
    BASE "${CMAKE_CURRENT_SOURCE_DIR}/../testdata/styles"
    FILES "${CMAKE_CURRENT_SOURCE_DIR}/../testdata/styles/osm-basic.json"
)

# The world basemap (public domain, style/basemap/README.md): shown zoomed out and where there
# are no charts yet, with no download needed.
qt_add_resources(chartplotter "basemap"
    PREFIX "/basemap"
    BASE "${CMAKE_CURRENT_SOURCE_DIR}/../style/basemap"
    FILES "${CMAKE_CURRENT_SOURCE_DIR}/../style/basemap/world-land.geojson"
          "${CMAKE_CURRENT_SOURCE_DIR}/../style/basemap/world-lakes.geojson"
          "${CMAKE_CURRENT_SOURCE_DIR}/../style/basemap/world-places.geojson"
)

# Which build this is, for Settings → About and bug reports: the commit,
# its date, and whether the tree had changes not committed. Worked out at configure time; both
# build scripts configure on every build.
find_package(Git QUIET)
set(APP_COMMIT "unknown")
set(APP_COMMIT_DATE "")
if(GIT_FOUND)
    set(git "${GIT_EXECUTABLE}" -c "safe.directory=${REPO_ROOT}" -C "${REPO_ROOT}")
    execute_process(COMMAND ${git} rev-parse --short=8 HEAD
                    OUTPUT_VARIABLE APP_COMMIT OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
    execute_process(COMMAND ${git} log -1 --format=%cd --date=format:%Y-%m-%d
                    OUTPUT_VARIABLE APP_COMMIT_DATE OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
    execute_process(COMMAND ${git} status --porcelain --untracked-files=no
                    OUTPUT_VARIABLE git_changes OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
    if(git_changes)
        string(APPEND APP_COMMIT " with changes")
    endif()
endif()
# Only main.cpp uses them, so only it is compiled again when they change.
set_source_files_properties(src/main.cpp PROPERTIES COMPILE_DEFINITIONS
    "APP_VERSION=\"${APP_VERSION}\";APP_COMMIT=\"${APP_COMMIT}\";APP_COMMIT_DATE=\"${APP_COMMIT_DATE}\"")

# The app icon (brand/app-icon, made by tools/brand/make-app-icons.py): in the window's corner,
# and on Windows also inside the exe, for Explorer and the taskbar.
set(ICON_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../brand/app-icon")
qt_add_resources(chartplotter "appicon"
    PREFIX "/icons"
    BASE "${ICON_DIR}/png"
    FILES "${ICON_DIR}/png/openwater-app-icon-16.png" "${ICON_DIR}/png/openwater-app-icon-24.png"
          "${ICON_DIR}/png/openwater-app-icon-32.png" "${ICON_DIR}/png/openwater-app-icon-48.png"
          "${ICON_DIR}/png/openwater-app-icon-64.png" "${ICON_DIR}/png/openwater-app-icon-128.png"
          "${ICON_DIR}/png/openwater-app-icon-256.png"
)
# The licence notices and texts (tools/make-notices.py), for Settings -> About -> Licences.
set(LICENCE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/licences")
qt_add_resources(chartplotter "licences"
    PREFIX "/licences"
    BASE "${LICENCE_DIR}"
    FILES "${LICENCE_DIR}/THIRD-PARTY-NOTICES.txt" "${LICENCE_DIR}/LGPL-3.0-only.txt"
          "${LICENCE_DIR}/GPL-3.0-only.txt" "${LICENCE_DIR}/BSD-2-Clause.txt" "${LICENCE_DIR}/MIT.txt"
          "${LICENCE_DIR}/MPL-2.0.txt"
)
if(WIN32)
    file(WRITE "${CMAKE_CURRENT_BINARY_DIR}/app-icon.rc" "IDI_ICON1 ICON \"${ICON_DIR}/openwater.ico\"
")
    target_sources(chartplotter PRIVATE "${CMAKE_CURRENT_BINARY_DIR}/app-icon.rc")
    # DPI awareness in the exe (Store certification, WACK); MSVC embeds a .manifest source.
    target_sources(chartplotter PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/chartplotter.manifest")
    set_property(SOURCE "${CMAKE_CURRENT_BINARY_DIR}/app-icon.rc" APPEND PROPERTY OBJECT_DEPENDS "${ICON_DIR}/openwater.ico")
endif()

target_link_libraries(chartplotter PRIVATE Qt::Quick Qt::Network QMapLibre::Core chartcore_cxx)
# CoreBridge and ChartStyles are QML types (QML_ELEMENT): the generated registrations include
# their headers by bare name.
target_include_directories(chartplotter PRIVATE src)
# Windows system libraries the Rust core's serial-port code uses (listing COM ports and their
# USB ids for the USB GPS, FR-GPS-006). Rust links these by itself for Rust programs, but not
# when the core is a static library inside this C++ app.
if(WIN32)
    target_link_libraries(chartplotter PRIVATE setupapi cfgmgr32 advapi32)
    # PlaySound, for the alarm (alarm_sound.cpp).
    target_link_libraries(chartplotter PRIVATE winmm)
    # Notifications for an alarm while the window is out of sight (alarm_notice.cpp): the
    # Windows Runtime, through the SDK's C++/WinRT headers.
    target_link_libraries(chartplotter PRIVATE windowsapp)
    # No console window for a user who starts the app (the log goes to a terminal when there is one).
    set_target_properties(chartplotter PROPERTIES WIN32_EXECUTABLE ON)
endif()
target_compile_options(chartplotter PRIVATE
    # Warnings for our code only: Qt's headers (#include <...>) are external.
    # C4702 (unreachable code) is reported for Qt's inline code after optimisation.
    $<$<CXX_COMPILER_ID:MSVC>:/W4 /permissive- /external:anglebrackets /external:W0 /wd4702>
    $<$<NOT:$<CXX_COMPILER_ID:MSVC>>:-Wall -Wextra -Wpedantic>
)

# Registers the MapLibre QML module (`import MapLibre`) with the app.
qmaplibre_quick_setup_plugins(chartplotter)

install(TARGETS chartplotter RUNTIME DESTINATION bin)

# The QML tests (tests/: the pure JavaScript of the QML, e.g. the dashboard's layouts, and
# components loaded alone): `ctest` runs them with Qt's qmltestrunner, without a screen, against
# a copy of the built module (tests/qml-module.cmake). Not when cross-compiling (the Pi).
if(NOT CMAKE_CROSSCOMPILING)
    enable_testing()
    find_program(QMLTESTRUNNER qmltestrunner
        HINTS "${QT6_INSTALL_PREFIX}/${QT6_INSTALL_BINS}" "${QT6_INSTALL_PREFIX}/${QT6_INSTALL_LIBEXECS}")
    if(QMLTESTRUNNER)
        set(QML_TEST_IMPORTS "${CMAKE_CURRENT_BINARY_DIR}/qmltest")
        add_test(NAME qml_module COMMAND "${CMAKE_COMMAND}" -D "SRC=${CMAKE_CURRENT_BINARY_DIR}/ChartPlotter"
            -D "DST=${QML_TEST_IMPORTS}/ChartPlotter" -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/qml-module.cmake")
        set_tests_properties(qml_module PROPERTIES FIXTURES_SETUP qml_module)
        add_test(NAME qml COMMAND "${QMLTESTRUNNER}" -platform offscreen -import "${QML_TEST_IMPORTS}"
            -input "${CMAKE_CURRENT_SOURCE_DIR}/tests")
        set_tests_properties(qml PROPERTIES FIXTURES_REQUIRED qml_module)
    else()
        message(WARNING "qmltestrunner not found: no QML tests (Debian: qt6-declarative-dev-tools, qml6-module-qttest)")
    endif()
    # qmllint over the app's QML (what it checks: .qmllint.ini). Any warning fails, so a
    # misspelled property on a typed object (core.settngs on CoreBridge) is caught before it runs.
    if(TARGET Qt6::qmllint)
        add_test(NAME qmllint COMMAND "${CMAKE_COMMAND}" -D "QMLLINT=$<TARGET_FILE:Qt6::qmllint>"
            -D "RSP=${CMAKE_CURRENT_BINARY_DIR}/.rcc/qmllint/chartplotter.rsp"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/qmllint.cmake")
    endif()
    add_test(NAME qml_colors COMMAND "${CMAKE_COMMAND}" -D "QML=${CMAKE_CURRENT_SOURCE_DIR}/qml"
        -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/qml-colors.cmake")
endif()
