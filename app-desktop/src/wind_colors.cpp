// ChartStyles' wind color shading (FR-ENV-003; chart_styles.h, windColors): the forecast's
// speeds as a picture of color bands for MapLibre, and the scale's colors for the key.
#include "chart_styles.h"
#include "run_files.h"

#include <QDir>
#include <QFile>
#include <QImage>
#include <QtMath>

#include "chart_styles_parts.h"
#include "chartcore_cxx/lib.h"  // palette_rgb (core/chartcore-ffi)
#include "rust_text.h"

#include <algorithm>
#include <cmath>
#include <limits>
#include <vector>

using chartstyles::fileUrl;
using chartstyles::windColorsNoneUrl;

namespace {

// The wind's color shading (FR-ENV-003): a band of one color for each step
// of the speed (5 knots, or 5 mph, or 10 km/h), not blended, so 5 and 10 knots are plainly
// different. The colors are PredictWind's legend's, as sailors switch between the two apps,
// each at the speed its band stands for: purple for calm, blue 5,
// green 10, yellow 15, orange 20, red 25, then darker reds to almost black at 45 and up.
constexpr QRgb kWindBands[] = {
    0x830cd7, 0x3436f3, 0x3bbd2c, 0xd2d503, 0xfc7a01,
    0xfd0500, 0xc90002, 0x930101, 0x650200, 0x380000,
};
constexpr int kWindBandCount = static_cast<int>(std::size(kWindBands));
// Mostly solid: the chart's land and water show through a little, so the
// shore and islands read; under the colors the app paints them one flat color each (ChartView.qml,
// plainWater and plainLand), so a band reads the same all over the water, a little darker on
// land, with no patches where charts meet.
constexpr int kWindAlpha = 200;
// How soft the edges between bands are: blended over this many of the picture's pixels each
// side (softer than a pixel, far less than a fully blended scale).
constexpr double kWindSoftPx = 2.0;

QString windColorsDir() {
    return runFile(QStringLiteral("wind-colors"));
}

}  // namespace

// A clear 1x1 PNG, for the shading's source before there's any wind.
QString chartstyles::windColorsNoneUrl() {
    static const QString url = [] {
        QDir().mkpath(windColorsDir());
        const QString path = windColorsDir() + QStringLiteral("/none.png");
        QImage clear(1, 1, QImage::Format_ARGB32);
        clear.fill(Qt::transparent);
        return clear.save(path) ? fileUrl(path) : QString();
    }();
    return url;
}

namespace {
// A day color in a palette (see ChartStyles::colour), as dark surfaces and accents are: dimmed
// at dusk and night, never turned light.
QRgb inPalette(QRgb day, const QString &palette) {
    if (palette == QStringLiteral("day")) return day;
    const QByteArray p = palette.toUtf8();
    return chartcore::palette_rgb(day & 0xffffffu, toRust(p), true);
}

}  // namespace

QString ChartStyles::windColors(const QByteArray &speeds, int cols, int rows, const QString &palette,
                                double knotsPerBand) {
    if (cols <= 0 || rows <= 0 || speeds.size() != static_cast<qsizetype>(cols) * rows * 2 || !(knotsPerBand > 0))
        return windColorsNoneUrl();
    auto found = m_windColors.constFind(palette);
    if (found == m_windColors.cend()) {
        QList<QRgb> bands;
        for (const QRgb day : kWindBands) {
            const QRgb rgb = inPalette(day, palette);
            bands << qRgba(qRed(rgb), qGreen(rgb), qBlue(rgb), kWindAlpha);
        }
        found = m_windColors.insert(palette, bands);
    }
    const QList<QRgb> &bands = *found;
    // The core's samples: hundredths of a knot, two bytes little-endian each; 65535 for none.
    constexpr int kNone = 0xffff;
    const auto *in = reinterpret_cast<const quint8 *>(speeds.constData());
    const auto at = [&](int r, int c) {
        const qsizetype k = (static_cast<qsizetype>(r) * cols + c) * 2;
        return in[k] | (in[k + 1] << 8);
    };
    // The barbs' rule (ADR-0010 §2: a barb and its color always agree): to
    // the nearest band, and calm under 3 kn (three fifths of a band, in other units). In bands:
    // band b's edges are at b - 0.5 and b + 0.5, the first's top and the second's bottom at 0.6.
    const double perBand = knotsPerBand * 100;
    const auto bandOf = [](double x) {
        return std::min(kWindBandCount - 1, x < 0.6 ? 0 : std::max(1, static_cast<int>(std::lround(x))));
    };
    const auto lowEdge = [](int b) { return b == 0 ? -1e9 : b == 1 ? 0.6 : b - 0.5; };
    const auto highEdge = [](int b) { return b >= kWindBandCount - 1 ? 1e9 : b == 0 ? 0.6 : b + 0.5; };
    // Three times the samples each way, the speed blended between them (in bands; NaN where
    // there's no forecast), so a band's edge follows the wind's shape, not the samples'.
    constexpr int kUp = 3;
    const int w = cols * kUp, h = rows * kUp;
    const double nan = std::numeric_limits<double>::quiet_NaN();
    std::vector<double> field(static_cast<size_t>(w) * h);
    for (int y = 0; y < h; ++y) {
        const double v = std::clamp((y + 0.5) / kUp - 0.5, 0.0, rows - 1.0);
        const int r0 = static_cast<int>(v), r1 = std::min(r0 + 1, rows - 1);
        const double fv = v - r0;
        for (int x = 0; x < w; ++x) {
            const double u = std::clamp((x + 0.5) / kUp - 0.5, 0.0, cols - 1.0);
            const int c0 = static_cast<int>(u), c1 = std::min(c0 + 1, cols - 1);
            const double fu = u - c0;
            const int q[4] = {at(r0, c0), at(r0, c1), at(r1, c0), at(r1, c1)};
            double value;
            if (std::any_of(std::begin(q), std::end(q), [](int b) { return b == kNone; })) {
                // Next to a place with no forecast: the nearest sample, none if that's one.
                const int b = q[(fv < 0.5 ? 0 : 2) + (fu < 0.5 ? 0 : 1)];
                value = b == kNone ? nan : b / perBand;
            } else {
                value = (q[0] * (1 - fu) * (1 - fv) + q[1] * fu * (1 - fv) + q[2] * (1 - fu) * fv + q[3] * fu * fv) /
                        perBand;
            }
            field[static_cast<size_t>(y) * w + x] = value;
        }
    }
    // Soft edges: near one, how far the pixel is from it, in pixels (the distance in bands over
    // how fast the speed changes there), blends the two bands' colors over kWindSoftPx each side,
    // eased (smoothstep) so the middle of a band stays its own color.
    const auto mix = [](QRgb a, QRgb b, double t) {
        const auto m = [t](int p, int q) { return static_cast<int>(std::lround(p + (q - p) * t)); };
        return qRgba(m(qRed(a), qRed(b)), m(qGreen(a), qGreen(b)), m(qBlue(a), qBlue(b)), m(qAlpha(a), qAlpha(b)));
    };
    const auto value = [&](int x, int y, double fallback) {
        const double f = field[static_cast<size_t>(std::clamp(y, 0, h - 1)) * w + std::clamp(x, 0, w - 1)];
        return std::isnan(f) ? fallback : f;
    };
    QImage image(w, h, QImage::Format_ARGB32);
    for (int y = 0; y < h; ++y) {
        auto *line = reinterpret_cast<QRgb *>(image.scanLine(y));
        for (int x = 0; x < w; ++x) {
            const double f = field[static_cast<size_t>(y) * w + x];
            if (std::isnan(f)) {
                line[x] = qRgba(0, 0, 0, 0);
                continue;
            }
            const int b = bandOf(f);
            const double gx = (value(x + 1, y, f) - value(x - 1, y, f)) / 2;
            const double gy = (value(x, y + 1, f) - value(x, y - 1, f)) / 2;
            const double slope = std::hypot(gx, gy);
            QRgb colour = bands[b];
            if (slope > 1e-9) {
                const double below = (f - lowEdge(b)) / slope, above = (highEdge(b) - f) / slope;
                // 50/50 at the edge, the band's own color kWindSoftPx in.
                const auto ease = [](double t) { return t * t * (3 - 2 * t); };
                if (below < kWindSoftPx && below <= above)
                    colour = mix(bands[std::max(0, b - 1)], colour, ease(0.5 + 0.5 * below / kWindSoftPx));
                else if (above < kWindSoftPx)
                    colour = mix(colour, bands[std::min(kWindBandCount - 1, b + 1)], ease(0.5 - 0.5 * above / kWindSoftPx));
            }
            line[x] = colour;
        }
    }
    QDir().mkpath(windColorsDir());
    const int seq = ++m_windSeq;
    const QString path = windColorsDir() + QStringLiteral("/wind-%1.png").arg(seq);
    // The one before may still be loading; older ones are done with.
    QFile::remove(windColorsDir() + QStringLiteral("/wind-%1.png").arg(seq - 3));
    // Light compression: quick to write, read once from the disk.
    return image.save(path, "PNG", 90) ? fileUrl(path) : windColorsNoneUrl();
}

QString ChartStyles::windColorsNone() const { return windColorsNoneUrl(); }

QStringList ChartStyles::windScale(const QString &palette) const {
    QStringList out;
    for (const QRgb rgb : kWindBands) out << QColor::fromRgb(inPalette(rgb, palette)).name();
    return out;
}
