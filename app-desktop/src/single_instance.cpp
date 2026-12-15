// One running copy of the app per settings file (single_instance.h).

#include "single_instance.h"

#include "run_files.h"

#include <QFileInfo>
#include <QLocalSocket>

#ifdef Q_OS_WIN
#include <windows.h>
#endif

SingleInstance::SingleInstance(const QString &settingsFile, QObject *parent) : QObject(parent) {
    m_name = QStringLiteral("chartplotter-") + appKey(settingsFile);
}

bool SingleInstance::claim() {
    QLocalSocket other;
    other.connectToServer(m_name);
    if (other.waitForConnected(300)) {
#ifdef Q_OS_WIN
        // This process was just started by the user, so Windows lets it hand the right to
        // come to the front to the first copy (else that one only blinks in the taskbar).
        AllowSetForegroundWindow(ASFW_ANY);
#endif
        other.write("show\n");
        other.waitForBytesWritten(1000);
        other.disconnectFromServer();
        return false;
    }
    QLocalServer::removeServer(m_name);  // a crashed copy's leftover (Unix sockets)
    connect(&m_server, &QLocalServer::newConnection, this, [this] {
        while (QLocalSocket *c = m_server.nextPendingConnection()) {
            // Kept until the other end hangs up: its request may still be on its way.
            connect(c, &QLocalSocket::disconnected, c, &QObject::deleteLater);
            // The request's line may already be here, or follow.
            connect(c, &QLocalSocket::readyRead, this, [this, c] { handle(c); });
            if (c->bytesAvailable() > 0) handle(c);
        }
    });
    // Only this user's processes may connect: --grab writes a file as this user, so another user
    // must not be able to ask for one. (A test flag can't guard it instead: tools/pi/grab.sh asks
    // the kiosk as it normally runs.) Not being able to listen is not worth refusing to start:
    // just no single-instance then.
    m_server.setSocketOptions(QLocalServer::UserAccessOption);
    m_server.listen(m_name);
    return true;
}

void SingleInstance::handle(QLocalSocket *c) {
    while (c->canReadLine()) {
        const QString line = QString::fromUtf8(c->readLine()).trimmed();
        if (line.startsWith(QLatin1String("grab "))) {
            // A picture, and nothing else: a .png at a full path (askGrab sends one).
            const QString file = line.mid(5);
            const bool png = QFileInfo(file).isAbsolute() && file.endsWith(QLatin1String(".png"), Qt::CaseInsensitive);
            const bool saved = png && m_grab && m_grab(file);
            c->write(!png  ? "failed: only a .png file at a full path\n"
                     : saved ? "ok\n"
                             : "failed: the window isn't ready or the file can't be written\n");
            c->flush();
            c->disconnectFromServer();
        } else {
            m_askedEarly = true;  // "show": a second start; it wants the window up front
            emit showRequested();
        }
    }
}

QString SingleInstance::askGrab(const QString &file) {
    QLocalSocket other;
    other.connectToServer(m_name);
    if (!other.waitForConnected(300)) return {};
    other.write(("grab " + file + "\n").toUtf8());
    other.waitForBytesWritten(1000);
    if (!other.waitForReadyRead(10000)) return QStringLiteral("failed: no answer");
    return QString::fromUtf8(other.readLine()).trimmed();
}
