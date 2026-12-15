// An alarm while the window is out of sight: minimized or behind another
// window, the sound alone doesn't say where it comes from or how to stop it. On Windows a
// notification says what the alarm is, with Silence and Show, and stays until answered (an
// "alarm" notification); silent itself, as the app already sounds. The taskbar button flashes
// too (QML, QWindow::alert). Elsewhere it does nothing: the Pi runs full screen.
#pragma once

#include <QObject>
#include <QString>

#include <memory>

class AlarmNotice : public QObject {
    Q_OBJECT

public:
    explicit AlarmNotice(QObject *parent = nullptr);
    ~AlarmNotice() override;

    // Show `text` (or change what's shown); "" takes it away.
    void show(const QString &text);

signals:
    // Its buttons (or a tap on it: Show).
    void silenceRequested();
    void showRequested();

private:
    void removeFromList();
    struct Impl;
    std::unique_ptr<Impl> m;
    QString m_text;
};
