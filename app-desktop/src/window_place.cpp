// Where the desktop window opens and how it comes forward. Left to Windows, a window on a setup
// of several monitors can open somewhere awkward, wider than the screen and half off its top: so
// it opens where it was last time, kept on a screen that's there now. A window system's matter,
// not the core's, so kept with Qt's QSettings (the registry on Windows). Not under eglfs, where
// the window is the whole screen.

#include "window_place.h"

#include <QGuiApplication>
#include <QQuickWindow>
#include <QScreen>
#include <QSettings>
#include <QTimer>

#include <algorithm>
#include <memory>

namespace {

// Fits `r` on a screen that's there now: the one it was on, else the main one; never wider
// or taller than the screen's free area (without the taskbar), and fully on it.
QRect onAScreen(QRect r) {
    QScreen *screen = r.isValid() ? QGuiApplication::screenAt(r.center()) : nullptr;
    if (screen == nullptr) screen = QGuiApplication::primaryScreen();
    if (screen == nullptr) return r;
    const QRect free = screen->availableGeometry();
    if (!r.isValid()) r = QRect(0, 0, 1280, 800);
    r.setSize(r.size().boundedTo(free.size()));
    if (!free.contains(r.center()) || !free.contains(r)) {
        // Off the screen, or partly: in the middle of it when it wasn't there at all,
        // else nudged in.
        if (!free.contains(r.center())) r.moveCenter(free.center());
        r.moveLeft(std::clamp(r.left(), free.left(), free.right() - r.width() + 1));
        r.moveTop(std::clamp(r.top(), free.top(), free.bottom() - r.height() + 1));
    }
    return r;
}

}  // namespace

void rememberPlacement(QQuickWindow *window) {
    QSettings saved(QStringLiteral("ChartPlotter"), QStringLiteral("ChartPlotter"));
    const QRect last = saved.value(QStringLiteral("window/geometry")).toRect();
    window->setGeometry(onAScreen(last));
    if (saved.value(QStringLiteral("window/maximized")).toBool()) window->setVisibility(QWindow::Maximized);
    // Full screen (FR-UI-012): the last choice; the first time, on for a small Linux screen (the
    // Pi's 7 in and the panel PC), where a title bar and panel take too much. A larger screen,
    // and Windows, start in a window.
    bool fullScreen = false;
#ifdef Q_OS_LINUX
    if (const QScreen *screen = QGuiApplication::primaryScreen()) fullScreen = screen->size().width() <= 1280;
#endif
    if (saved.value(QStringLiteral("window/fullscreen")).isValid())
        fullScreen = saved.value(QStringLiteral("window/fullscreen")).toBool();
    if (fullScreen) window->setVisibility(QWindow::FullScreen);

    // The title bar is the window manager's, drawn above the window's own area, and its size is
    // known only once the window is on screen: then keep the whole frame on the screen's free
    // area. On OpenPlotter's Openbox desktop the first window is placed just under the top
    // taskbar, its title bar hidden behind it, and it can't be moved.
    auto checked = std::make_shared<bool>(false);
    const auto keepFrameOn = [window, checked](bool visible) {
        if (!visible || *checked) return;
        *checked = true;
        // A moment for the window manager to put its frame round the window.
        QTimer::singleShot(400, window, [window] {
            if (window->visibility() != QWindow::Windowed || window->screen() == nullptr) return;
            const QRect free = window->screen()->availableGeometry();
            const QRect frame = window->frameGeometry();
            const QMargins m = window->frameMargins();
            if (frame.top() >= free.top() && frame.bottom() <= free.bottom()) return;
            QRect inner = window->geometry();
            inner.setHeight(qMin(inner.height(), free.height() - m.top() - m.bottom()));
            inner.moveTop(std::clamp(inner.top(), free.top() + m.top(), free.bottom() - m.bottom() - inner.height() + 1));
            window->setGeometry(inner);
        });
    };
    QObject::connect(window, &QWindow::visibleChanged, window, keepFrameOn);
    keepFrameOn(window->isVisible());

    auto normal = std::make_shared<QRect>(window->geometry());
    const auto track = [window, normal] {
        if (window->visibility() == QWindow::Windowed) *normal = window->geometry();
    };
    QObject::connect(window, &QWindow::xChanged, window, track);
    QObject::connect(window, &QWindow::yChanged, window, track);
    QObject::connect(window, &QWindow::widthChanged, window, track);
    QObject::connect(window, &QWindow::heightChanged, window, track);
    QObject::connect(qApp, &QGuiApplication::aboutToQuit, window, [window, normal] {
        QSettings s(QStringLiteral("ChartPlotter"), QStringLiteral("ChartPlotter"));
        s.setValue(QStringLiteral("window/geometry"), *normal);
        s.setValue(QStringLiteral("window/maximized"), window->visibility() == QWindow::Maximized);
        s.setValue(QStringLiteral("window/fullscreen"), window->visibility() == QWindow::FullScreen);
    });
}

void bringToFront(QQuickWindow *window) {
    if (window->visibility() == QWindow::Minimized) {
        window->setWindowStates(window->windowStates() & ~Qt::WindowMinimized);
        window->show();
    }
    if (window->visibility() == QWindow::Windowed) window->setGeometry(onAScreen(window->geometry()));
    window->show();
    window->raise();
    window->requestActivate();
}

