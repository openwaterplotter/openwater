// ChartPlotter desktop app's start: reads the command line, starts the Rust core, prepares the
// chart styles and loads the QML. The options for testing are listed in docs/dev/desktop.md;
// `--help` lists them all.
//
// Charts come from the chart manager (FR-ACQ-013): the charts folder holds the installed
// charts compiled into one chart set, which the map shows and reloads when it's rebuilt.
// Default folder: $CHARTPLOTTER_CHARTS, else "charts" in the app's data location. Without
// charts the map shows the built-in world map (--bench: the OpenStreetMap test map).
//
// --chart: show a compiled ENC chart from the data folder instead (<dir>/<name>.mbtiles with
// its generated style <name>.style.json, made by `enc_to_mbtiles`).
//
// --nmea: an NMEA 0183 TCP source, e.g. chartsim (default localhost:10110); "none" to
// connect to nothing.
//
// --data <dir> holds the map fonts (fonts/) and the --bench test map. Default:
// $CHARTPLOTTER_DATA, else ./data next to the executable.

#include <QCommandLineParser>
#include <QDir>
#include <QFileInfo>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QGuiApplication>
#include <QIcon>
#include <QInputDevice>
#include <QOpenGLContext>
#include <QOpenGLFunctions>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickWindow>
#include <QScreen>
#include <QSGRendererInterface>
#include <QSurfaceFormat>
#include <QStandardPaths>
#include <QSysInfo>
#include <QTimer>
#include <QtNumeric>

#ifdef Q_OS_WIN
#include <windows.h>
#endif

#include <QMapLibre/Utils>

#include <cstdio>
#include <exception>
#include <algorithm>
#include <memory>
#include <cstdlib>

#include "app_options.h"
#include "chart_styles.h"
#include "core_bridge.h"
#include "frame_counter.h"
#include "run_files.h"
#include "screen_turn.h"
#include "single_instance.h"
#include "start_failure.h"
#include "test_input.h"
#include "window_place.h"

namespace {

// --set key=value (repeatable): settings changed at start. A number or true/false if it reads as
// one, else text ("47.6,-122.4" stays text). False when one isn't key=value.
bool applySettings(CoreBridge *core, const QStringList &assignments) {
    for (const QString &assignment : assignments) {
        const qsizetype eq = assignment.indexOf(u'=');
        if (eq <= 0) {
            qCritical("--set wants key=value, e.g. units.depth=feet (got %s)", qPrintable(assignment));
            return false;
        }
        const QString text = assignment.mid(eq + 1);
        const QJsonDocument parsed = QJsonDocument::fromJson("[" + text.toUtf8() + "]");
        const bool one = parsed.isArray() && parsed.array().size() == 1;
        const QVariant value = one ? parsed.array().first().toVariant() : QVariant(text);
        core->setSetting(assignment.left(eq), value);
    }
    return true;
}

// The graphics chip and driver, for bug reports: asked on the render thread after the first
// frame (the OpenGL context is current then), handed to QML on this one.
void reportGraphics(QQuickWindow *window) {
    auto gpuAsked = std::make_shared<bool>(false);
    QObject::connect(
        window, &QQuickWindow::afterRendering, window,
        [window, gpuAsked] {
            QOpenGLContext *gl = QOpenGLContext::currentContext();
            if (*gpuAsked || gl == nullptr) return;
            *gpuAsked = true;
            const auto text = [gl](GLenum what) {
                const auto *s = reinterpret_cast<const char *>(gl->functions()->glGetString(what));
                return s == nullptr ? QString() : QString::fromLatin1(s);
            };
            const QString gpu = text(GL_RENDERER) + QStringLiteral(", ") + text(GL_VERSION);
            QMetaObject::invokeMethod(window, [window, gpu] { window->setProperty("gpu", gpu); });
        },
        Qt::DirectConnection);
}

// On the whole screen (the Pi's kiosk), a mark that the first picture is up: the boot splash
// waits for it before letting go of the screen, so there's no black between the two
// (FR-UI-003; tools/pi/plymouth/splash-handover.sh).
void markFirstPicture(QQuickWindow *window) {
    const QString mark =
        QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation) + QStringLiteral("/chartplotter-drawn");
    QFile::remove(mark);
    auto drawn = std::make_shared<bool>(false);
    QObject::connect(window, &QQuickWindow::frameSwapped, window, [mark, drawn] {
        if (*drawn) return;
        *drawn = true;
        QFile(mark).open(QIODevice::WriteOnly);
    });
}

}  // namespace

int main(int argc, char *argv[]) {
    // An exception nobody catches (MapLibre throws some) ends the program; say what it was first,
    // for the log and bug reports, instead of vanishing.
    std::set_terminate([] {
        try {
            if (const std::exception_ptr e = std::current_exception()) std::rethrow_exception(e);
        } catch (const std::exception &e) {
            std::fprintf(stderr, "Uncaught exception: %s\n", e.what());
        } catch (...) {
            std::fprintf(stderr, "Uncaught exception of an unknown kind\n");
        }
        std::fflush(stderr);
        std::abort();
    });
#ifdef Q_OS_WIN
    // A windows-subsystem program (no black console window beside the app when a user starts
    // it). Started from a terminal without redirection, borrow that terminal for the log and
    // --help output, as developers expect.
    if (!GetStdHandle(STD_ERROR_HANDLE) && AttachConsole(ATTACH_PARENT_PROCESS)) {
        FILE *f = nullptr;
        freopen_s(&f, "CONOUT$", "w", stdout);
        freopen_s(&f, "CONOUT$", "w", stderr);
    }
    // The package ships only the Basic and Windows Qt Quick Controls styles. File
    // dialogs are Windows' own; should Qt ever fall back to drawing one, it uses Basic rather
    // than looking for a style (FluentWinUI3 on Windows 11) that isn't there.
    if (qEnvironmentVariableIsEmpty("QT_QUICK_CONTROLS_STYLE"))
        qputenv("QT_QUICK_CONTROLS_STYLE", "Basic");
#endif
#ifdef Q_OS_LINUX
    // MapLibre's shaders are OpenGL ES ones. The kiosk (eglfs) is ES already; in a window under a
    // desktop (Wayland, X11) Qt would pick desktop GL, where they don't compile and the map stays blank.
    QSurfaceFormat format = QSurfaceFormat::defaultFormat();
    format.setRenderableType(QSurfaceFormat::OpenGLES);
    QSurfaceFormat::setDefaultFormat(format);
#endif
    // MapLibre draws with OpenGL (ES on the Pi); Qt Quick must use the same API.
    const auto rendererType = QMapLibre::supportedRendererType();
    QQuickWindow::setGraphicsApi(static_cast<QSGRendererInterface::GraphicsApi>(rendererType));

    QGuiApplication app(argc, argv);
    QGuiApplication::setApplicationName(QStringLiteral("ChartPlotter"));
#ifdef Q_OS_LINUX
    // The menu entry's name (openwater-chartplotter.desktop): how a Wayland desktop finds the
    // app's icon and name for its taskbar.
    QGuiApplication::setDesktopFileName(QStringLiteral("openwater-chartplotter"));
#endif
    {
        // The window's corner icon: the sizes in the resources, so Qt picks the sharpest.
        QIcon icon;
        for (const int px : {16, 24, 32, 48, 64, 128, 256})
            icon.addFile(QStringLiteral(":/icons/openwater-app-icon-%1.png").arg(px));
        QGuiApplication::setWindowIcon(icon);
    }

    QCommandLineParser args;
    args.addHelpOption();
    const AppOptions o;
    o.addTo(args);
    args.process(app);

    QString dataDir = args.value(o.data);
    if (dataDir.isEmpty()) dataDir = qEnvironmentVariable("CHARTPLOTTER_DATA");
    if (dataDir.isEmpty()) dataDir = QCoreApplication::applicationDirPath() + QStringLiteral("/data");
    // Absolute, as the working folder may move to the charts' drive (below).
    dataDir = QDir(dataDir).absolutePath();

    // Settings first (ADR-0006): they persist in one file per device.
    QString settingsPath = args.value(o.settings);
    if (settingsPath.isEmpty()) {
        const QString dir = QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation);
        QDir().mkpath(dir);
        settingsPath = dir + QStringLiteral("/settings.db");
    }
    settingsPath = QFileInfo(settingsPath).absoluteFilePath();

    // One copy per settings file: another start just brings the running window forward.
    auto *single = new SingleInstance(settingsPath, &app);
    if (args.isSet(o.grab)) {
        const QString answer = single->askGrab(QFileInfo(args.value(o.grab)).absoluteFilePath());
        std::printf("grab: %s\n", answer.isEmpty() ? "no copy is running" : qPrintable(answer));
        return answer == QLatin1String("ok") ? 0 : 1;
    }
    if (!args.isSet(o.newInstance) && !single->claim()) return 0;
    useRunFiles(settingsPath);

    QString chartsDir = args.value(o.charts);
    if (chartsDir.isEmpty()) chartsDir = qEnvironmentVariable("CHARTPLOTTER_CHARTS");
    if (chartsDir.isEmpty())
        chartsDir = QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation) + QStringLiteral("/charts");
    // Absolute, so About shows where it really is and the core finds its disk.
    chartsDir = QDir(chartsDir).absolutePath();
    QDir().mkpath(chartsDir);
#ifdef Q_OS_WIN
    // MapLibre reads a chart set's tiles by a path without its drive letter, which Windows takes
    // as on the working folder's drive (chart_styles.cpp): so work on the charts' drive. Every
    // path given has been made absolute above.
    if (QDir::currentPath().left(2).compare(chartsDir.left(2), Qt::CaseInsensitive) != 0)
        QDir::setCurrent(chartsDir);
#endif

    // --chart: one fixed chart. Otherwise QML shows the chart set and falls back to the
    // OSM test map, or to a blank sea, until there is one.
    const QStringList hide = args.value(o.hide).split(u',', Qt::SkipEmptyParts);
    PreparedStyle fixed;
    if (args.isSet(o.chart)) {
        fixed = prepareStyle(dataDir, dataDir, args.value(o.chart), hide);
        if (fixed.url.isEmpty()) return 1;
    }
    // The OSM test map only for the S1 benchmark (tools/pi/measure-s1.sh); otherwise no charts
    // means the built-in world map.
    const PreparedStyle osm = args.isSet(o.bench) ? prepareStyle(dataDir, dataDir, {}, hide) : PreparedStyle{};
    const PreparedStyle blank = blankStyle(dataDir);
    auto *chartStyles = new ChartStyles(dataDir, chartsDir, &app);
    const bool bench = args.isSet(o.bench);
    // The app opens on the dashboard. A test of the map (the benchmark, a
    // fixed cell, a view, taps and drags) starts on the chart instead, unless it names a --page.
    QString startPage = args.value(o.page);
    if (startPage.isEmpty()) {
        const bool onMap = bench || args.isSet(o.chart) || args.isSet(o.view)
            || args.isSet(o.tap) || args.isSet(o.drag) || args.isSet(o.wheel)
            || args.isSet(o.paletteChange) || args.isSet(o.safetyChange)
            || args.isSet(o.touchTargets);
        startPage = onMap ? QStringLiteral("chart") : QStringLiteral("dashboard");
    }

    // The Rust core starts here (its own thread) and lives until the app exits.
    CoreBridge *core = nullptr;
    try {
        core = new CoreBridge(&app);
    } catch (const rust::Error &e) {
        std::fprintf(stderr, "The core couldn't start: %s\n", e.what());
        return showStartFailure(QString::fromUtf8(e.what()));
    }
    if (const QString nmea = args.value(o.nmea); !nmea.isEmpty() && nmea != QStringLiteral("none")) {
        const qsizetype colon = nmea.lastIndexOf(u':');
        bool portOk = false;
        const int port = colon > 0 ? nmea.mid(colon + 1).toInt(&portOk) : 0;
        if (!portOk || port <= 0 || port > 65535) {
            qCritical("--nmea wants host:port, e.g. localhost:10110 (got %s)", qPrintable(nmea));
            return 1;
        }
        core->connectTcp(nmea.left(colon), port);
    }
    // A new install (no settings file yet) gets the first run's steps (FirstRun.qml, FR-UI-008).
    const bool newInstall = !QFileInfo::exists(settingsPath);
    core->settingsOpen(settingsPath);
    if (newInstall) core->setSetting(QStringLiteral("app.setup_step"), 1);
    if (!applySettings(core, args.values(o.set))) return 1;
    core->chartsOpen(chartsDir);
    if (args.isSet(o.importFile)) core->importRead(QUrl::fromLocalFile(args.value(o.importFile)));

    // devices() returns a copy: held once, so begin and end are of the same list.
    const QList<const QInputDevice *> inputDevices = QInputDevice::devices();
    const bool hasTouchScreen = std::any_of(inputDevices.cbegin(), inputDevices.cend(), [](const QInputDevice *d) {
        return d->type() == QInputDevice::DeviceType::TouchScreen;
    });
    QQmlApplicationEngine engine;
    QVariantMap initial{
        // --chart: the style, the chart's contour depths (to pick the safety contour) and bounds.
        {QStringLiteral("fixedStyleUrl"), fixed.url},
        {QStringLiteral("fixedContours"), fixed.metadata.value(QStringLiteral("chartplotter:contours")).toVariant()},
        {QStringLiteral("fixedBounds"), fixed.metadata.value(QStringLiteral("chartplotter:bounds")).toVariant()},
        {QStringLiteral("osmStyleUrl"), osm.url},
        {QStringLiteral("blankStyleUrl"), blank.url},
        {QStringLiteral("chartStyles"), QVariant::fromValue(chartStyles)},
        {QStringLiteral("startView"), args.value(o.view)},
        {QStringLiteral("paletteChangeTo"), args.value(o.paletteChange)},
        {QStringLiteral("safetyChangeTo"),
         args.isSet(o.safetyChange) ? args.value(o.safetyChange).toDouble() : qQNaN()},
        {QStringLiteral("timeShiftTo"),
         args.isSet(o.timeShift) ? args.value(o.timeShift).toDouble() * 3600.0 : qQNaN()},
        {QStringLiteral("bench"), bench},
        // A scripted run (screenshots): no first-run notice over what's being checked.
        // (Unless the run sets app.notice_accepted itself, to look at the notice.)
        {QStringLiteral("scripted"),
         args.isSet(o.screenshot)
             && !args.values(o.set).join(u' ').contains(QStringLiteral("app.notice_accepted"))},
        {QStringLiteral("openChartsAtStart"), args.isSet(o.openCharts)},
        {QStringLiteral("getChartsAtStart"), args.isSet(o.chartsGet)},
        {QStringLiteral("startPage"), startPage},
        {QStringLiteral("startSize"), args.value(o.size)},
        {QStringLiteral("benchMode"), args.value(o.benchMode)},
        {QStringLiteral("keyboardAlways"), args.isSet(o.keyboard)},
        // A touch screen: text fields get a keyboard button (FR-UI-010), as there may be no keyboard.
        {QStringLiteral("touchScreen"), hasTouchScreen},
        {QStringLiteral("touchTargets"), args.isSet(o.touchTargets)},
        // The system's Save and Open dialogs where there's a desktop to show them (Windows); else
        // the app's own list of places (ADR-0009 §4).
        {QStringLiteral("fileDialogs"),
         QSysInfo::productType() == QLatin1String("windows") && !args.isSet(o.inAppFiles)},
        {QStringLiteral("core"), QVariant::fromValue(core)},
        // Which build and where its files are, for Settings → About and bug reports.
        {QStringLiteral("buildInfo"),
         QVariantMap{
             {QStringLiteral("version"), QStringLiteral(APP_VERSION)},
             {QStringLiteral("commit"), QStringLiteral(APP_COMMIT)},
             {QStringLiteral("commitDate"), QStringLiteral(APP_COMMIT_DATE)},
             {QStringLiteral("qt"), QString::fromLatin1(qVersion())},
             {QStringLiteral("platform"), QGuiApplication::platformName()},
             {QStringLiteral("os"), QSysInfo::prettyProductName()},
             {QStringLiteral("settingsFile"), QDir::toNativeSeparators(settingsPath)},
             {QStringLiteral("chartsFolder"), QDir::toNativeSeparators(chartsDir)},
             {QStringLiteral("dataFolder"), QDir::toNativeSeparators(QDir(dataDir).absolutePath())},
         }},
    };
    // --on-screen x,y: a test window on one monitor, at its top left, and not taking the focus
    // from what the user is doing on another. Set before the window shows:
    // showing it takes the focus otherwise.
    if (const QStringList at = args.value(o.onScreen).split(u','); at.size() == 2) {
        if (const QScreen *screen = QGuiApplication::screenAt(QPoint(at[0].toInt(), at[1].toInt()))) {
            const QRect free = screen->availableGeometry();
            initial.insert(QStringLiteral("x"), free.left() + 24);
            initial.insert(QStringLiteral("y"), free.top() + 48);
            initial.insert(QStringLiteral("showLater"), true);
        }
    }
    engine.setInitialProperties(initial);
    engine.loadFromModule("ChartPlotter", "Main");
    if (engine.rootObjects().isEmpty()) return 1;

    auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().constFirst());
    // --on-screen: shown here without being activated (Qt on Windows reads this property at
    // show()), so the user's window keeps the focus.
    if (window->property("showLater").toBool()) {
        window->setProperty("_q_showWithoutActivating", true);
#ifdef Q_OS_WIN
        // Windows can use the launcher's show mode ("normal", which activates) for a process's
        // first ShowWindow: shown here first, explicitly without activating.
        ::ShowWindow(reinterpret_cast<HWND>(window->winId()), SW_SHOWNOACTIVATE);
#endif
        window->show();
    }
    QObject::connect(single, &SingleInstance::showRequested, window, [window] { bringToFront(window); });
    QObject::connect(core, &CoreBridge::showWindowRequested, window, [window] { bringToFront(window); });
    single->setGrabHandler([window](const QString &file) { return window->grabWindow().save(file); });
    if (single->askedEarly()) bringToFront(window);  // started again while this one was starting
    // Where the window was last time, on a window system (not eglfs: the whole screen). Not for
    // test runs, which set their own size or take a screenshot, so they don't move it.
    if (QGuiApplication::platformName() != QStringLiteral("eglfs") && !args.isSet(o.size)
        && !args.isSet(o.screenshot))
        rememberPlacement(window);
    if (args.isSet(o.fullScreen)) window->setVisibility(QWindow::FullScreen);
    reportGraphics(window);
    if (QGuiApplication::platformName() == QStringLiteral("eglfs")) markFirstPicture(window);
    auto *frames = new FrameCounter(window, bench, &app);
    frames->setActive(bench);
    window->setProperty("frameCounter", QVariant::fromValue(frames));
    // The picture follows the device where it has an accelerometer (the F10R), or --turn.
    const int turn = args.value(o.turn).toInt();
    new ScreenTurn(window, args.isSet(o.turn) && turn % 90 == 0 ? (turn % 360 + 360) % 360 : -1, &app);

    startTestInput(window, core, args, o);

    const int exitCode = QGuiApplication::exec();

    // Workaround for a MapLibre Native Qt 4.0 bug: destroying its map item (when the
    // engine goes out of scope) frees OpenGL resources on the GUI thread, where the
    // render thread's GL context isn't current, and crashes in QOpenGLContext::functions()
    // (seen on the Pi). MapLibre should free them on
    // the render thread from QQuickItem::releaseResources(). Until it does, leave without
    // running destructors: everything that must be saved is saved before this point, and
    // the OS frees the GPU memory of an exiting process anyway.
    // So also take away an alarm's notification here (alarm_notice.h): no destructor will.
    // The core is the exception: it's stopped and its thread waited for (CoreBridge::stop), so
    // a track, an export or a settings write under way finishes.
    core->alarmNotify(QString());
    core->stop();
    std::fflush(nullptr);
    std::_Exit(exitCode);
}
