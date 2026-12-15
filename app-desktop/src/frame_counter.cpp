#include "frame_counter.h"

#include <QQuickWindow>
#include <cstdio>

namespace {
constexpr int ReportIntervalMs = 2000;
}

FrameCounter::FrameCounter(QQuickWindow *window, bool printToStdout, QObject *parent)
    : QObject(parent), m_window(window), m_print(printToStdout) {
    connect(&m_timer, &QTimer::timeout, this, &FrameCounter::report);
}

void FrameCounter::setActive(bool on) {
    if (on == active()) return;
    if (on) {
        // frameSwapped is emitted from the render thread once per presented frame; a
        // queued connection brings it to this (GUI) thread, so m_frames needs no lock.
        m_swapped = connect(m_window, &QQuickWindow::frameSwapped, this, [this] { ++m_frames; },
                            Qt::QueuedConnection);
        m_frames = 0;
        m_clock.start();
        m_timer.start(ReportIntervalMs);
    } else {
        disconnect(m_swapped);
        m_timer.stop();
    }
    m_fps = qQNaN();
    emit fpsChanged();
    emit activeChanged();
}

void FrameCounter::report() {
    const qint64 elapsedMs = m_clock.restart();
    m_fps = elapsedMs > 0 ? m_frames * 1000.0 / static_cast<double>(elapsedMs) : 0.0;
    m_frames = 0;
    emit fpsChanged();
    if (m_print) {
        std::printf("fps %.1f\n", m_fps);
        std::fflush(stdout);
    }
}
