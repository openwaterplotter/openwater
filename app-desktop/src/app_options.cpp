// The desktop app's command line (app_options.h).

#include "app_options.h"

#include <QCommandLineParser>

AppOptions::AppOptions()
    : data(QStringLiteral("data"), QStringLiteral("Folder with the map data."), QStringLiteral("dir")),
      bench(QStringLiteral("bench"), QStringLiteral("Pan and zoom continuously and print frames per second.")),
      screenshot(QStringLiteral("screenshot"), QStringLiteral("Save what is drawn after a few seconds to <file>, then quit."), QStringLiteral("file")),
      benchMode(QStringLiteral("bench-mode"), QStringLiteral("What --bench does: 'panzoom' (default), 'pan' (fixed zoom, like following own ship) or " "'drag' (strokes of a finger across the map, through the real input path)."), QStringLiteral("mode"), QStringLiteral("panzoom")),
      hide(QStringLiteral("hide"), QStringLiteral("Comma-separated style layer id prefixes to leave out."), QStringLiteral("prefixes")),
      nmea(QStringLiteral("nmea"), QStringLiteral("Test: also read NMEA 0183 from a TCP source, host:port."), QStringLiteral("host:port")),
      chart(QStringLiteral("chart"), QStringLiteral("Show the compiled ENC chart <name> from the data folder."), QStringLiteral("name")),
      settings(QStringLiteral("settings"), QStringLiteral("Settings file (default: settings.db in the app's data location)."), QStringLiteral("file")),
      set(QStringLiteral("set"), QStringLiteral("Test: change a setting at start, e.g. units.depth=feet (repeatable)."), QStringLiteral("key=value")),
      paletteChange(QStringLiteral("palette-change"), QStringLiteral("Test: switch the colors to <palette> (day, dusk, night) 4 s after start."), QStringLiteral("palette")),
      timeShift(QStringLiteral("time-shift"), QStringLiteral("Test: move the timeline <hours> ahead, 6 s after start (tiles that follow it)."), QStringLiteral("hours")),
      safetyChange(QStringLiteral("safety-change"), QStringLiteral("Test: change the safety depth to <m> 4 s after start, like the +/- buttons."), QStringLiteral("m")),
      view(QStringLiteral("view"), QStringLiteral("Start the map at lat,lon,zoom (e.g. 47.68,-122.41,14)."), QStringLiteral("lat,lon,zoom")),
      charts(QStringLiteral("charts"), QStringLiteral("Folder for the chart manager's charts."), QStringLiteral("dir")),
      openCharts(QStringLiteral("open-charts"), QStringLiteral("Test: open the chart manager at start.")),
      page(QStringLiteral("page"), QStringLiteral("Test: start on a page, e.g. settings/units."), QStringLiteral("page")),
      size(QStringLiteral("size"), QStringLiteral("Test: window size WxH, e.g. 800x480 (not on eglfs)."), QStringLiteral("WxH")),
      onScreen(QStringLiteral("on-screen"), QStringLiteral("Test: open on the monitor that has desktop point x,y, without taking the focus " "(so a test window keeps to one screen, out of the way)."), QStringLiteral("x,y")),
      importFile(QStringLiteral("import"), QStringLiteral("Test: read a GPX file to import at start (with --page storage)."), QStringLiteral("file")),
      chartsGet(QStringLiteral("charts-get"), QStringLiteral("Test: press \"Get charts\" at start (with --open-charts).")),
      grab(QStringLiteral("grab"), QStringLiteral("Ask the copy already running to save what it shows to <file>, then quit (on a kiosk, " "run with QT_QPA_PLATFORM=offscreen)."), QStringLiteral("file")),
      screenshotAfter(QStringLiteral("screenshot-after"), QStringLiteral("Seconds before --screenshot is taken (default 8)."), QStringLiteral("s"), QStringLiteral("8")),
      stateOut(QStringLiteral("state-out"), QStringLiteral("Test: with --screenshot, also save the core's state (JSON) to <file>, for scripted checks."), QStringLiteral("file")),
      tap(QStringLiteral("tap"), QStringLiteral("Test: tap the window at x,y (logical pixels), 5 s after start."), QStringLiteral("x,y")),
      tapAfter(QStringLiteral("tap-after"), QStringLiteral("Seconds before --tap (default 5)."), QStringLiteral("s"), QStringLiteral("5")),
      drag(QStringLiteral("drag"), QStringLiteral("Test: drag from x1,y1 to x2,y2 (logical pixels), at --drag-after."), QStringLiteral("x1,y1,x2,y2")),
      dragAfter(QStringLiteral("drag-after"), QStringLiteral("Seconds before --drag and --wheel (default: --tap-after)."), QStringLiteral("s")),
      wheel(QStringLiteral("wheel"), QStringLiteral("Test: turn the mouse wheel one notch away (zoom in) at x,y (logical pixels), at --drag-after."), QStringLiteral("x,y")),
      touchTargets(QStringLiteral("touch-targets"), QStringLiteral("Test: five numbered crosshairs to tap, for calibrating a touch screen; each tap is " "marked and printed (with --turn 0, in the screen's own pixels).")),
      keyboard(QStringLiteral("keyboard"), QStringLiteral("Test: show the on-screen keyboard for text fields, as on a touch screen.")),
      inAppFiles(QStringLiteral("in-app-files"), QStringLiteral("Test: import and export through the app's own list of places (USB drives, this " "device), as on the Pi, instead of the system's dialogs.")),
      turn(QStringLiteral("turn"), QStringLiteral("Test: turn the picture by 0, 90, 180 or 270 degrees instead of following the device."), QStringLiteral("degrees")),
      newInstance(QStringLiteral("new-instance"), QStringLiteral("Test: start even when the app is already running with the same settings.")),
      fullScreen(QStringLiteral("fullscreen"), QStringLiteral("Test: start full screen (a run with --size or --screenshot doesn't keep the saved choice).")) {}

void AppOptions::addTo(QCommandLineParser &parser) const {
    parser.addOptions({data, bench, screenshot, benchMode, hide, nmea, chart, settings, set, paletteChange, timeShift, safetyChange, view, charts, openCharts, page, size, onScreen, importFile, chartsGet, grab, screenshotAfter, stateOut, tap, tapAfter, drag, dragAfter, wheel, touchTargets, keyboard, inAppFiles, turn, newInstance, fullScreen});
}
