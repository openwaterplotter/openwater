// The desktop app's scripted input for tests (docs/dev/desktop.md, "Test hooks"): taps, drags and
// a wheel notch delivered as a user's would be, the drag benchmark, and a screenshot that ends the
// run. Each is set going at start, on a timer.

#include "test_input.h"

#include "core_bridge.h"

#include <QCommandLineParser>
#include <QFile>
#include <QGuiApplication>
#include <QQuickWindow>
#include <QTimer>

#include <cmath>
#include <cstdio>
#include <memory>

void startTestInput(QQuickWindow *window, const CoreBridge *core, const QCommandLineParser &args, const AppOptions &o) {
    // --tap: a real press and release, delivered like a finger's, so what gets it (the map,
    // or a button over it) is what a user would see. Repeated: one every 2 s after the first.
    int tapNumber = 0;
    for (const QString &tap : args.values(o.tap)) {
        const QStringList xy = tap.split(u',');
        if (xy.size() != 2) continue;
        const QPointF at(xy[0].toDouble(), xy[1].toDouble());
        const int number = tapNumber++;
        const ulong pressed = 1000 + number * 2000;
        // Held 80 ms, with timestamps, as a finger would.
        QTimer::singleShot(args.value(o.tapAfter).toInt() * 1000 + number * 2000, window, [window, at, pressed] {
            const QPointF global = window->mapToGlobal(at);
            QMouseEvent press(QEvent::MouseButtonPress, at, global, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
            press.setTimestamp(pressed);
            QGuiApplication::sendEvent(window, &press);
            QTimer::singleShot(80, window, [window, at, global, pressed] {
                QMouseEvent release(QEvent::MouseButtonRelease, at, global, Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
                release.setTimestamp(pressed + 80);
                QGuiApplication::sendEvent(window, &release);
            });
        });
    }

    // --drag x1,y1,x2,y2: a press, 20 moves over 0.4 s and a release, like a finger's drag
    // (to check what a drag moves: a waypoint, or the map). After --tap by default, or later
    // (--drag-after), e.g. on a panel the tap opened.
    const int dragAfterMs =
        (args.isSet(o.dragAfter) ? args.value(o.dragAfter) : args.value(o.tapAfter)).toInt() * 1000;
    if (const QStringList d = args.value(o.drag).split(u','); d.size() == 4) {
        const QPointF from(d[0].toDouble(), d[1].toDouble()), to(d[2].toDouble(), d[3].toDouble());
        QTimer::singleShot(dragAfterMs, window, [window, from, to] {
            const auto send = [window](QEvent::Type type, QPointF at, Qt::MouseButtons buttons, ulong ms) {
                // A move changes no button (the left one stays held): Qt::NoButton.
                const Qt::MouseButton changed = type == QEvent::MouseMove ? Qt::NoButton : Qt::LeftButton;
                QMouseEvent e(type, at, window->mapToGlobal(at), changed, buttons, Qt::NoModifier);
                e.setTimestamp(ms);
                QGuiApplication::sendEvent(window, &e);
            };
            send(QEvent::MouseButtonPress, from, Qt::LeftButton, 1000);
            constexpr int steps = 20;
            for (int i = 1; i <= steps; ++i) {
                QTimer::singleShot(i * 20, window, [send, from, to, i] {
                    send(QEvent::MouseMove, from + (to - from) * i / steps, Qt::LeftButton, 1000 + i * 20);
                });
            }
            QTimer::singleShot(steps * 20 + 40, window, [send, to] {
                send(QEvent::MouseButtonRelease, to, Qt::NoButton, 1000 + steps * 20 + 40);
            });
        });
    }

    // --bench --bench-mode drag: a finger's strokes across the screen, forever, from 8 s in: a press, 30
    // moves 16 ms apart (about 900 px a second), a release, then the next stroke turned 40 degrees.
    // Unlike the other modes, which set the map's position, this goes through the touch handlers and
    // everything bound to the map as it moves (the route, the overlays), as a real drag does.
    if (args.isSet(o.bench) && args.value(o.benchMode) == QLatin1String("drag")) {
        struct DragBench {
            int stroke = 0;
            int step = -1;
            ulong ms = 100000;
        };
        auto bench = std::make_shared<DragBench>();
        auto *ticker = new QTimer(window);
        ticker->setInterval(16);
        QObject::connect(ticker, &QTimer::timeout, window, [window, bench] {
            constexpr int steps = 30;
            constexpr double reach = 220;
            const QPointF centre(window->width() / 2.0, window->height() / 2.0);
            const double angle = bench->stroke * 0.7;
            const QPointF dir(std::cos(angle), std::sin(angle));
            const QPointF from = centre - dir * reach, to = centre + dir * reach;
            const auto send = [window, bench](QEvent::Type type, QPointF at, Qt::MouseButtons buttons) {
                const Qt::MouseButton changed = type == QEvent::MouseMove ? Qt::NoButton : Qt::LeftButton;
                QMouseEvent e(type, at, window->mapToGlobal(at), changed, buttons, Qt::NoModifier);
                e.setTimestamp(bench->ms += 16);
                QGuiApplication::sendEvent(window, &e);
            };
            if (bench->step < 0) {
                send(QEvent::MouseButtonPress, from, Qt::LeftButton);
                bench->step = 0;
            } else if (bench->step < steps) {
                ++bench->step;
                send(QEvent::MouseMove, from + (to - from) * bench->step / steps, Qt::LeftButton);
            } else {
                send(QEvent::MouseButtonRelease, to, Qt::NoButton);
                bench->step = -1;
                ++bench->stroke;
            }
        });
        QTimer::singleShot(8000, window, [ticker] { ticker->start(); });
    }

    // --wheel x,y: one notch of a mouse wheel (what scrolls a list, or zooms the map).
    if (const QStringList xy = args.value(o.wheel).split(u','); xy.size() == 2) {
        const QPointF at(xy[0].toDouble(), xy[1].toDouble());
        QTimer::singleShot(dragAfterMs, window, [window, at] {
            QWheelEvent e(at, window->mapToGlobal(at), QPoint(), QPoint(0, 120), Qt::NoButton, Qt::NoModifier,
                          Qt::NoScrollPhase, false);
            QGuiApplication::sendEvent(window, &e);
        });
    }

    if (args.isSet(o.screenshot)) {
        // Long enough (8 s by default) for the style, fonts and first tiles to load.
        // --state-out: the state at the same moment, which tools/tests/end_to_end.py checks.
        QTimer::singleShot(args.value(o.screenshotAfter).toInt() * 1000, window,
                           [window, core, path = args.value(o.screenshot), statePath = args.value(o.stateOut)] {
            bool saved = window->grabWindow().save(path);
            std::printf("screenshot %s: %s\n", saved ? "saved" : "FAILED", qPrintable(path));
            if (!statePath.isEmpty()) {
                QFile out(statePath);
                const bool written = out.open(QIODevice::WriteOnly) && out.write(core->stateJson()) >= 0;
                std::printf("state %s: %s\n", written ? "saved" : "FAILED", qPrintable(statePath));
                saved = saved && written;
            }
            std::fflush(stdout);
            QCoreApplication::exit(saved ? 0 : 1);
        });
    }
}
