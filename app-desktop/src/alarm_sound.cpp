#include "alarm_sound.h"
#include "run_files.h"

#include <algorithm>
#include <cmath>

#include <QDir>
#include <QFile>
#include <QProcess>
#include <QtEndian>
#include <QtMath>

#ifdef Q_OS_WIN
#define NOMINMAX  // windows.h's min/max macros would break std::min
#include <windows.h>
#include <mmsystem.h>
#endif

namespace {

constexpr int Rate = 22050;
// How often the tones repeat while an alarm sounds.
constexpr int RepeatMs = 2000;

void put16(QByteArray &out, quint16 v) {
    const quint16 le = qToLittleEndian(v);
    out.append(reinterpret_cast<const char *>(&le), 2);
}

void put32(QByteArray &out, quint32 v) {
    const quint32 le = qToLittleEndian(v);
    out.append(reinterpret_cast<const char *>(&le), 4);
}

// A tone of `hz` for `seconds`, faded in and out over 5 ms so it doesn't click.
void tone(QVector<qint16> &samples, double hz, double seconds) {
    const int n = int(seconds * Rate);
    const int fade = Rate / 200;
    for (int i = 0; i < n; ++i) {
        const double edge = std::min({1.0, double(i) / fade, double(n - i) / fade});
        samples.append(qint16(0.55 * 32767 * edge * std::sin(2 * M_PI * hz * i / Rate)));
    }
}

void silence(QVector<qint16> &samples, double seconds) {
    samples.append(QVector<qint16>(int(seconds * Rate), 0));
}

// A struck bell's note: loud at once, then dying away over `seconds`.
void bell(QVector<qint16> &samples, double hz, double seconds, double loud) {
    const int n = int(seconds * Rate);
    const int fade = Rate / 400;
    for (int i = 0; i < n; ++i) {
        const double t = double(i) / Rate;
        const double edge = std::min(1.0, double(i) / fade) * std::exp(-4.0 * t / seconds);
        const double v = std::sin(2 * M_PI * hz * t) + 0.25 * std::sin(4 * M_PI * hz * t);
        samples.append(qint16(loud * 32767 * edge * v / 1.25));
    }
}

QByteArray wavOf(const QVector<qint16> &s);

// Two rising tones (A5 then D6), twice: urgent, but not a smoke alarm.
QByteArray alarmWav() {
    QVector<qint16> s;
    for (int i = 0; i < 2; ++i) {
        tone(s, 880, 0.16);
        silence(s, 0.04);
        tone(s, 1175, 0.16);
        silence(s, 0.12);
    }
    return wavOf(s);
}

// An alarm clock: four short beeps (C7), repeated every second; the countdown timer's.
constexpr int ClockMs = 1000;
QByteArray clockWav() {
    QVector<qint16> s;
    for (int i = 0; i < 4; ++i) {
        tone(s, 2093, 0.07);
        silence(s, 0.06);
    }
    return wavOf(s);
}

// Two soft bell notes, falling (E6 then C6): "have a look", not "act now".
QByteArray chimeWav() {
    QVector<qint16> s;
    bell(s, 1319, 0.35, 0.4);
    bell(s, 1047, 0.7, 0.4);
    return wavOf(s);
}

QByteArray wavOf(const QVector<qint16> &s) {
    const quint32 bytes = quint32(s.size() * 2);
    QByteArray wav;
    wav.append("RIFF");
    put32(wav, 36 + bytes);
    wav.append("WAVEfmt ");
    put32(wav, 16);
    put16(wav, 1);  // PCM
    put16(wav, 1);  // mono
    put32(wav, Rate);
    put32(wav, Rate * 2);
    put16(wav, 2);
    put16(wav, 16);
    wav.append("data");
    put32(wav, bytes);
    for (qint16 v : s)
        put16(wav, quint16(v));
    return wav;
}

}  // namespace

AlarmSound::AlarmSound(QObject *parent)
    : QObject(parent), m_wav(alarmWav()), m_chimeWav(chimeWav()), m_clockWav(clockWav()) {
    m_repeat.setInterval(RepeatMs);
    connect(&m_repeat, &QTimer::timeout, this, &AlarmSound::play);
}

void AlarmSound::setSounding(bool on, bool clockOnly) {
    if (on == m_repeat.isActive() && clockOnly == m_clockOnly)
        return;
    m_clockOnly = clockOnly;
    m_repeat.setInterval(clockOnly ? ClockMs : RepeatMs);
    if (on) {
        play();
        m_repeat.start();
    } else {
        m_repeat.stop();
    }
}

void AlarmSound::play() {
    const bool ok = m_clockOnly ? playWav(m_clockWav, m_clockFile, QStringLiteral("openwater-clock.wav"))
                                : playWav(m_wav, m_file, QStringLiteral("openwater-alarm.wav"));
    if (!ok)
        m_repeat.stop();
}

void AlarmSound::chime() {
    if (!m_repeat.isActive())
        playWav(m_chimeWav, m_chimeFile, QStringLiteral("openwater-chime.wav"));
}

bool AlarmSound::playWav(const QByteArray &wav, QString &file, const QString &name) {
#ifdef Q_OS_WIN
    Q_UNUSED(file);
    Q_UNUSED(name);
    // Asynchronous, from memory that lives as long as this object.
    PlaySoundW(reinterpret_cast<LPCWSTR>(wav.constData()), nullptr, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
#elif defined(Q_OS_LINUX) && !defined(Q_OS_ANDROID)
    if (file.isEmpty()) {
        const QString path = runFile(name);
        QFile f(path);
        if (!f.open(QIODevice::WriteOnly) || f.write(wav) != wav.size()) {
            qWarning("alarm: can't write %s, no sound", qPrintable(path));
            return false;
        }
        file = path;
    }
    // A device with no aplay (or no sound card) still shows the alarm.
    if (!QProcess::startDetached(QStringLiteral("aplay"), {QStringLiteral("-q"), file}))
        qWarning("alarm: aplay isn't available, no sound");
#else
    Q_UNUSED(wav);
    Q_UNUSED(file);
    Q_UNUSED(name);
#endif
    return true;
}
