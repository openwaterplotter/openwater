// One running copy of the app per settings file: a second start asks the first to come to the
// front, then quits. It can also ask the first to save a picture of what it shows (--grab: for a
// kiosk, where nothing else can see the screen). The key is the settings file, so a test run with its own --settings file
// (or --new-instance) is a separate app, as when a developer tries a change next to a running one.
#pragma once

#include <QLocalServer>
#include <QObject>
#include <QString>

#include <functional>

class SingleInstance : public QObject {
    Q_OBJECT
public:
    explicit SingleInstance(const QString &settingsFile, QObject *parent = nullptr);

    // True when this is the first copy (it now listens for later ones). False when another
    // copy was found and told to show itself: this one should exit.
    bool claim();

    // A second start came before the window existed (it still wants showing).
    bool askedEarly() const { return m_askedEarly; }

    // Ask the running copy to save a picture of its window to `file`: its answer ("ok" or why
    // not), or empty when there is no running copy. Waits a few seconds.
    QString askGrab(const QString &file);

    // What the running copy does when asked to grab: true if it saved the picture.
    void setGrabHandler(std::function<bool(const QString &)> handler) { m_grab = std::move(handler); }

signals:
    void showRequested();

private:
    QString m_name;
    QLocalServer m_server;
    bool m_askedEarly = false;
    std::function<bool(const QString &)> m_grab;

    void handle(QLocalSocket *c);
};
