// The alarm's sound (docs/09 §9.4, FR-DAT-010): two rising tones, repeated every couple of
// seconds while an alarm sounds. Made here as a WAV in memory rather than shipped as a file,
// and played by what the system already has: PlaySound on Windows, aplay (ALSA's player,
// part of Raspberry Pi OS and Debian) on Linux. No Qt Multimedia, so no new libraries.
#pragma once

#include <QByteArray>
#include <QObject>
#include <QString>
#include <QTimer>

class AlarmSound : public QObject {
    Q_OBJECT

public:
    explicit AlarmSound(QObject *parent = nullptr);

    // Start or stop sounding; the first tones play at once. `clockOnly`: only the countdown
    // timer is sounding, so an alarm clock's beeps, not the danger alarm.
    void setSounding(bool on, bool clockOnly = false);

    // A chime, once: a new danger ahead (FR-NAV-012), a softer sound than the alarm's. Not
    // while the alarm sounds.
    void chime();

private:
    void play();
    // Plays `wav` (`file`: its temporary copy for aplay on Linux, written the first time).
    bool playWav(const QByteArray &wav, QString &file, const QString &name);

    QTimer m_repeat;
    QByteArray m_wav;
    QByteArray m_chimeWav;
    QByteArray m_clockWav;
    bool m_clockOnly = false;
    // Linux: each WAV written once to a temporary file for aplay.
    QString m_file;
    QString m_chimeFile;
    QString m_clockFile;
};
