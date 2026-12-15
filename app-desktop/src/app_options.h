// The desktop app's command line (`--help` lists it; docs/dev/desktop.md, "Test hooks", says
// how the test options are used). Most are for testing: they stay in release builds, because
// the Pi's screenshots (--grab) and the scripted checks run against the build that ships.
#pragma once

#include <QCommandLineOption>

class QCommandLineParser;

struct AppOptions {
    AppOptions();
    // Adds them all to `parser`.
    void addTo(QCommandLineParser &parser) const;

    const QCommandLineOption data;
    const QCommandLineOption bench;
    const QCommandLineOption screenshot;
    const QCommandLineOption benchMode;
    const QCommandLineOption hide;
    // The boat's own connections are settings (Settings → Connections). This is for testing,
    // e.g. --nmea localhost:10110 for chartsim, and isn't saved.
    const QCommandLineOption nmea;
    const QCommandLineOption chart;
    const QCommandLineOption settings;
    const QCommandLineOption set;
    const QCommandLineOption paletteChange;
    const QCommandLineOption timeShift;
    const QCommandLineOption safetyChange;
    const QCommandLineOption view;
    const QCommandLineOption charts;
    const QCommandLineOption openCharts;
    const QCommandLineOption page;
    const QCommandLineOption size;
    const QCommandLineOption onScreen;
    const QCommandLineOption importFile;
    const QCommandLineOption chartsGet;
    const QCommandLineOption grab;
    const QCommandLineOption screenshotAfter;
    const QCommandLineOption stateOut;
    const QCommandLineOption tap;
    const QCommandLineOption tapAfter;
    const QCommandLineOption drag;
    const QCommandLineOption dragAfter;
    const QCommandLineOption wheel;
    const QCommandLineOption touchTargets;
    const QCommandLineOption keyboard;
    const QCommandLineOption inAppFiles;
    const QCommandLineOption turn;
    const QCommandLineOption newInstance;
    const QCommandLineOption fullScreen;
};
