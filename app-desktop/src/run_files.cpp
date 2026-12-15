// The folder for files other code reads from disk (run_files.h). In the user's own cache folder,
// not the shared temp folder: no other user can put a file or a link there for the app to write
// through. One folder per settings file, so a test copy beside the user's (its own --settings)
// doesn't overwrite the user's styles and icons. Reused from run to run: the app leaves without
// running destructors (main.cpp), so a folder made per run would never be removed.

#include "run_files.h"

#include <QCryptographicHash>
#include <QDir>
#include <QFileInfo>
#include <QRegularExpression>
#include <QStandardPaths>

namespace {

QString &folder() {
    static QString dir;
    return dir;
}

}  // namespace

QString appKey(const QString &settingsFile) {
    const QString canonical = QFileInfo(settingsFile).absoluteFilePath().toLower();
    return QString::fromLatin1(QCryptographicHash::hash(canonical.toUtf8(), QCryptographicHash::Sha1).toHex().left(16));
}

void useRunFiles(const QString &settingsFile) {
    folder() = QStandardPaths::writableLocation(QStandardPaths::CacheLocation) + QStringLiteral("/run-")
        + appKey(settingsFile);
    QDir().mkpath(folder());
}

QString runFile(const QString &name) {
    static const QRegularExpression plain(QStringLiteral("^[A-Za-z0-9_.-]+$"));
    if (folder().isEmpty() || !plain.match(name).hasMatch() || name.startsWith(u'.')) {
        qWarning("not a file name for the app's files: %s", qPrintable(name));
        return {};
    }
    return folder() + u'/' + name;
}
