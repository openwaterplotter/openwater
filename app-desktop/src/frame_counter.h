// Counts the frames a window actually draws, against the frame-rate target
// (NFR-PERF-001). Qt Quick only draws when something changes, so an idle map counts 0.
// Counts only while `active` (bench mode, or Settings' diagnostics shown): otherwise every
// frame would post an event to the GUI thread and the timer wake an idle app.
#pragma once

#include <QElapsedTimer>
#include <QObject>
#include <QTimer>
#include <QtNumeric>

class QQuickWindow;

class FrameCounter : public QObject {
    Q_OBJECT
    // Frames per second over the last report interval; QML shows it on screen.
    // NaN until the first interval since it was made active.
    Q_PROPERTY(double fps READ fps NOTIFY fpsChanged)
    Q_PROPERTY(bool active READ active WRITE setActive NOTIFY activeChanged)

public:
    // `printToStdout`: also print a line per interval, for the benchmark log.
    FrameCounter(QQuickWindow *window, bool printToStdout, QObject *parent = nullptr);

    double fps() const { return m_fps; }
    bool active() const { return m_timer.isActive(); }
    void setActive(bool on);

signals:
    void fpsChanged();
    void activeChanged();

private:
    void report();

    QQuickWindow *m_window;
    QMetaObject::Connection m_swapped;

    QTimer m_timer;
    QElapsedTimer m_clock;
    int m_frames = 0;
    double m_fps = qQNaN();
    bool m_print = false;
};
