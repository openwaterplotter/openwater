#include "screen_turn.h"

#include <QDir>
#include <QFile>
#include <QQuickItem>
#include <QQuickWindow>

#include <chrono>
#include <cmath>
#include <optional>

namespace {

// How long the device must stay in a new position before the picture turns: long enough
// that a wave or a moment's tilt doesn't turn it, short enough to feel like a tablet.
constexpr qint64 kHoldMs = 1000;
// A reading every half second is plenty for that, and each costs the sensor a wake-up.
constexpr auto kSampleEvery = std::chrono::milliseconds(500);

std::optional<double> readNumber(const QString &path) {
    QFile f(path);
    if (!f.open(QIODevice::ReadOnly)) return std::nullopt;
    bool ok = false;
    const double v = f.readAll().trimmed().toDouble(&ok);
    return ok ? std::optional<double>(v) : std::nullopt;
}

// Whether this is the F10R, by its device tree (the board's own, which its card boots with). Its
// accelerometer's axes against the screen were measured in each position; another device's may
// lie any other way, and its picture would be turned wrong.
bool isF10R() {
    QFile f(QStringLiteral("/proc/device-tree/compatible"));
    return f.open(QIODevice::ReadOnly) && f.readAll().contains("rockchip,rk3399-tve1030g-avb");
}

// The first IIO device that is an accelerometer (its name says so, e.g. "lsm6ds3_accel").
QString findAccelerometer() {
    const QDir iio(QStringLiteral("/sys/bus/iio/devices"));
    for (const QString &dev : iio.entryList({QStringLiteral("iio:device*")}, QDir::Dirs)) {
        const QString path = iio.filePath(dev);
        QFile name(path + QStringLiteral("/name"));
        if (name.open(QIODevice::ReadOnly) && name.readAll().contains("accel")
            && QFile::exists(path + QStringLiteral("/in_accel_x_raw")))
            return path;
    }
    return {};
}

}  // namespace

ScreenTurn::ScreenTurn(QQuickWindow *window, int fixed, QObject *parent)
    : QObject(parent), m_window(window) {
    // The root item is resized by the window: turn it again afterwards.
    connect(window, &QWindow::widthChanged, this, &ScreenTurn::apply, Qt::QueuedConnection);
    connect(window, &QWindow::heightChanged, this, &ScreenTurn::apply, Qt::QueuedConnection);
    if (fixed >= 0) {
        m_turn = fixed;
    } else if (const QString accel = isF10R() ? findAccelerometer() : QString(); !accel.isEmpty()) {
        m_reader = std::thread([this, accel] {
            while (!m_stop.load()) {
                const auto x = readNumber(accel + QStringLiteral("/in_accel_x_raw"));
                const auto y = readNumber(accel + QStringLiteral("/in_accel_y_raw"));
                const auto z = readNumber(accel + QStringLiteral("/in_accel_z_raw"));
                // The decision is made on this object's (the GUI) thread.
                if (x && y && z) {
                    QMetaObject::invokeMethod(
                        this, [this, x = *x, y = *y, z = *z] { decide(x, y, z); }, Qt::QueuedConnection);
                }
                // In short steps, so stopping doesn't wait out a whole interval.
                for (auto slept = std::chrono::milliseconds(0); slept < kSampleEvery && !m_stop.load();
                     slept += std::chrono::milliseconds(50))
                    std::this_thread::sleep_for(std::chrono::milliseconds(50));
            }
        });
    }
    apply();
}

ScreenTurn::~ScreenTurn() {
    m_stop.store(true);
    if (m_reader.joinable()) m_reader.join();
}

void ScreenTurn::decide(double x, double y, double z) {
    // Which screen edge is down. Only when the device stands up clearly (gravity mostly in
    // the screen's plane) and leans clearly one way; lying flat or in between, it stays.
    const double g = std::hypot(x, y, z);
    const double ax = std::abs(x), ay = std::abs(y);
    if (g <= 0 || std::max(ax, ay) < 0.6 * g || std::max(ax, ay) < 1.5 * std::min(ax, ay)) {
        m_candidate = m_turn;
        return;
    }
    // The F10R's accelerometer against its screen (isF10R): gravity along -x needs a 270° turn,
    // along +y none.
    int turn;
    if (ax > ay)
        turn = x < 0 ? 270 : 90;
    else
        turn = y > 0 ? 0 : 180;
    if (turn != m_candidate) {
        m_candidate = turn;
        m_since.start();
    } else if (turn != m_turn && m_since.elapsed() >= kHoldMs) {
        m_turn = turn;
        apply();
    }
}

void ScreenTurn::apply() {
    QQuickItem *root = m_window->contentItem();
    const double w = m_window->width(), h = m_window->height();
    const bool across = m_turn % 180 != 0;
    // Sideways, the root item is as wide as the screen is tall, and turned about the
    // screen's middle (its own middle is the default origin).
    const double rw = across ? h : w, rh = across ? w : h;
    root->setSize(QSizeF(rw, rh));
    root->setPosition(QPointF((w - rw) / 2, (h - rh) / 2));
    root->setRotation(m_turn);
}
