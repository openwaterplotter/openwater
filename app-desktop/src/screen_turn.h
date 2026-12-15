// Turns the picture with the device (auto-rotate on the F10R panel PC,
// whose screen is natively portrait and whose display hardware can't turn it). Reads the
// accelerometer through Linux's IIO files and turns the window's root item a quarter turn
// at a time; Qt maps touches through the same turn. Only on the F10R, whose accelerometer's
// axes against its screen are known; anywhere else (Windows, the Pi, another device with an
// accelerometer) it does nothing, unless a turn is fixed (--turn).
#pragma once

#include <QElapsedTimer>
#include <QObject>
#include <QString>

#include <atomic>
#include <thread>

class QQuickWindow;

class ScreenTurn : public QObject {
    Q_OBJECT

public:
    // `fixed`: 0, 90, 180 or 270 to hold that turn instead of following the device; -1 to follow.
    ScreenTurn(QQuickWindow *window, int fixed, QObject *parent = nullptr);
    ~ScreenTurn() override;

private:
    void decide(double x, double y, double z);
    void apply();

    QQuickWindow *m_window;
    // Reading the sensor blocks (it wakes, measures and sleeps at each read): on a thread of
    // its own, never the one that draws and takes touches, which would lag.
    std::thread m_reader;
    std::atomic<bool> m_stop{false};
    // The turn shown, and the one the device has held since m_since (shown after a while).
    int m_turn = 0;
    int m_candidate = 0;
    QElapsedTimer m_since;
};
