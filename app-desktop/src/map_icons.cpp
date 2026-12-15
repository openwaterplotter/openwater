// ChartStyles' icons (chart_styles.h): the boat, ships, rescue beacons, markers, AIS aids to
// navigation, current arrows and wind barbs, painted with QPainter at twice their shown size and
// saved as PNG files for MapLibre.
#include "chart_styles.h"
#include "run_files.h"

#include <QFile>
#include <QImage>
#include <QPainter>
#include <QPainterPath>
#include <QtMath>

#include <algorithm>
#include <cmath>
#include <numbers>

namespace {

// An icon as <name>.png in the app's files (run_files.h), the path MapLibre loads it from; one of
// the same name is removed first. Empty when it can't be written.
QString saveIcon(const QImage &image, const QString &name) {
    const QString path = runFile(name + QStringLiteral(".png"));
    if (path.isEmpty()) return {};
    QFile::remove(path);
    return image.save(path) ? path : QString();
}

}  // namespace

QString ChartStyles::boatIcon(const QColor &fill, const QColor &outline, const QString &name) const {
    constexpr int size = 64;  // drawn at 2x, shown at half size: crisp on any screen
    QImage image(size, size, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    // Pointing up (north): tip, right wing, notch, left wing.
    QPainterPath arrow;
    arrow.moveTo(32, 4);
    arrow.lineTo(54, 58);
    arrow.lineTo(32, 46);
    arrow.lineTo(10, 58);
    arrow.closeSubpath();
    p.setPen(QPen(outline, 5, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.setBrush(fill);
    p.drawPath(arrow);
    p.end();
    return saveIcon(image, name);
}

QString ChartStyles::shipIcon(const QColor &fill, const QColor &outline, const QString &name, bool lost) const {
    constexpr int size = 64;  // drawn at 2x, like the boat
    QImage image(size, size, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    // An acute triangle, pointing up (north), centred on the ship's position.
    QPainterPath triangle;
    triangle.moveTo(32, 5);
    triangle.lineTo(47, 59);
    triangle.lineTo(17, 59);
    triangle.closeSubpath();
    p.setPen(QPen(outline, 5, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.setBrush(fill);
    p.drawPath(triangle);
    if (lost) {
        // Two lines across it, in the outline's colour over the fill's.
        for (const QColor &c : {outline, fill}) {
            p.setPen(QPen(c, c == outline ? 9 : 4, Qt::SolidLine, Qt::RoundCap));
            p.drawLine(QPointF(12, 18), QPointF(52, 54));
            p.drawLine(QPointF(52, 18), QPointF(12, 54));
        }
    }
    p.end();
    return saveIcon(image, name);
}

QString ChartStyles::beaconIcon(const QColor &ink, const QColor &outline, const QString &name) const {
    constexpr int size = 64;  // drawn at 2x
    QImage image(size, size, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    // IEC 62288's AIS-SART: a circle with a cross in it, the outline's colour under the ink's so
    // it stands out on any chart.
    for (const QColor &c : {outline, ink}) {
        const double w = c == outline ? 11 : 5;
        p.setPen(QPen(c, w, Qt::SolidLine, Qt::RoundCap));
        p.setBrush(Qt::NoBrush);
        p.drawEllipse(QPointF(32, 32), 24, 24);
        p.drawLine(QPointF(17, 17), QPointF(47, 47));
        p.drawLine(QPointF(47, 17), QPointF(17, 47));
    }
    p.end();
    return saveIcon(image, name);
}

QString ChartStyles::markerIcon(const QString &kind, const QColor &fill, const QColor &ink, const QColor &outline,
                                const QString &name) const {
    constexpr int size = 64;  // drawn at 2x
    constexpr double c = size / 2.0;
    QImage image(size, size, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    // The badge: the same for every kind, so a marker is told from the chart's own symbols.
    p.setPen(QPen(outline, 5));
    p.setBrush(fill);
    p.drawEllipse(QPointF(c, c), 27, 27);
    // The picture, in a box about 30 pixels across in the middle.
    p.setPen(QPen(ink, 3.5, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.setBrush(Qt::NoBrush);
    if (kind == QLatin1String("fish")) {
        // Body pointing left, tail on the right, an eye.
        p.setBrush(ink);
        p.drawEllipse(QPointF(28, 32), 12, 7);
        QPainterPath tail;
        tail.moveTo(38, 32);
        tail.lineTo(48, 24);
        tail.lineTo(48, 40);
        tail.closeSubpath();
        p.drawPath(tail);
        p.setPen(Qt::NoPen);
        p.setBrush(fill);
        p.drawEllipse(QPointF(22, 30), 2.2, 2.2);
    } else if (kind == QLatin1String("crab_pot")) {
        // A trap: a box with its mesh, and the float line above it.
        p.drawRect(QRectF(19, 27, 26, 17));
        p.drawLine(QPointF(28, 27), QPointF(28, 44));
        p.drawLine(QPointF(36, 27), QPointF(36, 44));
        p.drawLine(QPointF(19, 35.5), QPointF(45, 35.5));
        p.drawLine(QPointF(32, 27), QPointF(32, 20));
        p.setBrush(ink);
        p.drawEllipse(QPointF(32, 18), 3.5, 3.5);
    } else if (kind == QLatin1String("rock")) {
        // A lumpy stone, filled.
        QPainterPath rock;
        rock.moveTo(17, 42);
        rock.lineTo(21, 30);
        rock.lineTo(28, 23);
        rock.lineTo(37, 25);
        rock.lineTo(44, 32);
        rock.lineTo(47, 42);
        rock.closeSubpath();
        p.setBrush(ink);
        p.drawPath(rock);
    } else if (kind == QLatin1String("obstruction")) {
        // A warning triangle with "!".
        QPainterPath triangle;
        triangle.moveTo(32, 17);
        triangle.lineTo(47, 44);
        triangle.lineTo(17, 44);
        triangle.closeSubpath();
        p.drawPath(triangle);
        p.drawLine(QPointF(32, 26), QPointF(32, 35));
        p.setPen(Qt::NoPen);
        p.setBrush(ink);
        p.drawEllipse(QPointF(32, 40), 2.2, 2.2);
    } else if (kind == QLatin1String("anchorage")) {
        // An anchor: ring, shank, stock, arms.
        p.drawEllipse(QPointF(32, 19), 3.5, 3.5);
        p.drawLine(QPointF(32, 23), QPointF(32, 46));
        p.drawLine(QPointF(25, 28), QPointF(39, 28));
        p.drawArc(QRectF(19, 30, 26, 16), 180 * 16, 180 * 16);
    } else if (kind == QLatin1String("favorite")) {
        // A five-pointed star, filled.
        QPainterPath star;
        for (int i = 0; i < 10; ++i) {
            const double r = i % 2 == 0 ? 15.0 : 6.5;
            const double a = -std::numbers::pi / 2 + i * std::numbers::pi / 5;
            const QPointF pt(c + r * std::cos(a), c + 1 + r * std::sin(a));
            if (i == 0)
                star.moveTo(pt);
            else
                star.lineTo(pt);
        }
        star.closeSubpath();
        p.setBrush(ink);
        p.drawPath(star);
    } else if (kind == QLatin1String("dive")) {
        // The diver-down flag: red with a white diagonal, whatever the palette (it's a flag).
        const QRectF flag(18, 21, 28, 22);
        p.setPen(QPen(ink, 2.5));
        p.setBrush(QColor(0xd9, 0x2d, 0x20));
        p.drawRect(flag);
        p.setPen(QPen(Qt::white, 5, Qt::SolidLine, Qt::FlatCap));
        p.setClipRect(flag);
        p.drawLine(flag.topLeft(), flag.bottomRight());
        p.setClipping(false);
    } else {
        // A plain marker: a dot.
        p.setPen(Qt::NoPen);
        p.setBrush(ink);
        p.drawEllipse(QPointF(c, c), 6, 6);
    }
    p.end();
    return saveIcon(image, name);
}

QString ChartStyles::atonIcon(const QString &symbol, const QColor &magenta, const QColor &outline,
                              const QString &name) const {
    constexpr int size = 64;  // drawn at 2x
    constexpr double c = size / 2.0;
    QImage image(size, size, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    // Chart No. 1 S 17-18 (ECDIS): a magenta radio station circle, with the outline's colour
    // under it so it shows on any chart.
    for (const QColor &col : {outline, magenta}) {
        p.setPen(QPen(col, col == outline ? 9 : 4));
        p.setBrush(Qt::NoBrush);
        p.drawEllipse(QPointF(c, c), 24, 24);
    }
    // Inside, for a virtual aid, what kind of mark it stands for.
    const QColor black(0x1b, 0x1f, 0x24), yellow(0xf2, 0xd0, 0x1c), red(0xd9, 0x2d, 0x20), green(0x2f, 0x9e, 0x44);
    p.setPen(QPen(black, 2));
    auto disc = [&](const QColor &fill) {
        p.setBrush(fill);
        p.drawEllipse(QPointF(c, c), 14, 14);
    };
    auto dot = [&](double dy, double r) {
        p.setBrush(black);
        p.drawEllipse(QPointF(c, c + dy), r, r);
    };
    // A small triangle (a cardinal topmark cone), point up or down, centred `dy` below the middle.
    auto cone = [&](double dy, bool up) {
        const double s = up ? -1 : 1;
        QPolygonF t;
        t << QPointF(c - 7, c + dy - 5 * s) << QPointF(c + 7, c + dy - 5 * s) << QPointF(c, c + dy + 5 * s);
        p.setBrush(black);
        p.drawPolygon(t);
    };
    if (symbol == QLatin1String("north") || symbol == QLatin1String("south") ||
        symbol == QLatin1String("east") || symbol == QLatin1String("west")) {
        disc(yellow);
        // North: both up; south: both down; east: apart (up, down); west: together (down, up).
        const bool top = symbol == QLatin1String("north") || symbol == QLatin1String("east");
        const bool bottom = symbol == QLatin1String("north") || symbol == QLatin1String("west");
        cone(-6, top);
        cone(6, bottom);
    } else if (symbol == QLatin1String("port")) {
        // A green can.
        QPolygonF can;
        can << QPointF(c - 10, c + 8) << QPointF(c - 5, c - 8) << QPointF(c + 10, c - 8) << QPointF(c + 5, c + 8);
        p.setBrush(green);
        p.drawPolygon(can);
    } else if (symbol == QLatin1String("starboard")) {
        // A red cone.
        QPolygonF cone;
        cone << QPointF(c, c - 10) << QPointF(c + 10, c + 8) << QPointF(c - 10, c + 8);
        p.setBrush(red);
        p.drawPolygon(cone);
    } else if (symbol == QLatin1String("danger")) {
        disc(red);
        dot(-5, 3.5);
        dot(5, 3.5);
    } else if (symbol == QLatin1String("safe")) {
        disc(red);
        dot(0, 3);
    } else if (symbol == QLatin1String("special")) {
        disc(yellow);
        dot(0, 3);
    } else if (symbol == QLatin1String("virtual")) {
        p.setPen(Qt::NoPen);
        p.setBrush(magenta);
        p.drawEllipse(QPointF(c, c), 4, 4);
    }
    p.end();
    return saveIcon(image, name);
}

QString ChartStyles::currentIcon(const QColor &fill, const QColor &outline, const QString &name, int length) const {
    const int w = qBound(40, length, 400), h = 48;  // drawn at 2x, as the boat is
    QImage image(w, h, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    // Pointing east: a shaft of one thickness from the left edge, then a head of one size (the
    // shortest arrow is long enough for the whole head: the marks in it are placed for that).
    const double tail = 5, tip = w - 5, head = qMin(32.0, (tip - tail) * 0.55);
    QPainterPath arrow;
    arrow.moveTo(tail, 17);
    arrow.lineTo(tip - head, 17);
    arrow.lineTo(tip - head, 4);
    arrow.lineTo(tip, 24);
    arrow.lineTo(tip - head, 44);
    arrow.lineTo(tip - head, 31);
    arrow.lineTo(tail, 31);
    arrow.closeSubpath();
    p.setPen(QPen(outline, 4, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.setBrush(fill);
    p.drawPath(arrow);
    p.end();
    return saveIcon(image, name);
}

QString ChartStyles::currentMarkIcon(const QColor &colour, const QString &name, bool forward) const {
    QImage image(32, 48, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    QPainterPath triangle;
    // 12 long and 16 tall, centered: the head narrows toward its tip, so pointing back it has to be
    // small enough for its flat side to fit where the head is still 18 tall.
    if (forward) {
        triangle.moveTo(10, 16);
        triangle.lineTo(10, 32);
        triangle.lineTo(22, 24);
    } else {
        triangle.moveTo(22, 16);
        triangle.lineTo(22, 32);
        triangle.lineTo(10, 24);
    }
    triangle.closeSubpath();
    p.setPen(Qt::NoPen);
    p.setBrush(colour);
    p.drawPath(triangle);
    p.end();
    return saveIcon(image, name);
}

QString ChartStyles::currentSlackIcon(const QColor &fill, const QColor &outline, const QString &name, int length) const {
    const int w = qBound(40, length, 400), h = 48;
    QImage image(w, h, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    const double left = 5, right = w - 5, head = qMin(32.0, (right - left) * 0.3);
    QPainterPath arrow;
    arrow.moveTo(left, 24);
    arrow.lineTo(left + head, 4);
    arrow.lineTo(left + head, 17);
    arrow.lineTo(right - head, 17);
    arrow.lineTo(right - head, 4);
    arrow.lineTo(right, 24);
    arrow.lineTo(right - head, 44);
    arrow.lineTo(right - head, 31);
    arrow.lineTo(left + head, 31);
    arrow.lineTo(left + head, 44);
    arrow.closeSubpath();
    p.setPen(QPen(outline, 4, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.setBrush(fill);
    p.drawPath(arrow);
    p.end();
    return saveIcon(image, name);
}

QString ChartStyles::windBarbIcon(const QColor &ink, const QColor &halo, const QString &name, int knots, bool south) const {
    const int size = 96;
    const double c = size / 2.0, staff = 40, spacing = 7, full = 22, slant = qDegreesToRadians(65.0);
    const double side = south ? -1 : 1;
    QImage image(size, size, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    // The shape, drawn twice: wide in the halo's colour, then in ink.
    QPainterPath lines, pennants;
    if (knots <= 0) {
        lines.addEllipse(QPointF(c, c), 7, 7);
    } else {
        const double tip = c - staff;
        lines.moveTo(c, c);
        lines.lineTo(c, tip);
        int left = (knots + 2) / 5 * 5;
        double y = tip;
        // Pennants (50 kn) from the end: a triangle on the staff, one feather's spacing wide.
        for (; left >= 50; left -= 50) {
            QPolygonF flag;
            flag << QPointF(c, y) << QPointF(c + side * full * std::sin(slant), y - full * std::cos(slant) + spacing)
                 << QPointF(c, y + spacing);
            pennants.addPolygon(flag);
            pennants.closeSubpath();
            y += spacing + 2;
        }
        // A lone half feather is set in from the end, so it isn't read as a full one.
        if (left == 5 && y == tip) y += spacing;
        for (; left >= 5; left -= 10) {
            const double len = left >= 10 ? full : full / 2;
            lines.moveTo(c, y);
            lines.lineTo(c + side * len * std::sin(slant), y - len * std::cos(slant));
            y += spacing;
        }
    }
    p.setBrush(Qt::NoBrush);
    p.setPen(QPen(halo, 8, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.drawPath(lines);
    p.setBrush(halo);
    p.drawPath(pennants);
    p.setBrush(Qt::NoBrush);
    p.setPen(QPen(ink, 3, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.drawPath(lines);
    p.setPen(QPen(ink, 1.5, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.setBrush(ink);
    p.drawPath(pennants);
    p.end();
    return saveIcon(image, name);
}

QString ChartStyles::windArrowIcon(const QColor &ink, const QColor &halo, const QString &name) const {
    const int size = 64;
    const double c = size / 2.0;
    QImage image(size, size, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    // A shaft and a head, centered on the spot: the head ahead, the way the wind blows.
    QPainterPath shaft;
    shaft.moveTo(c, c + 18);
    shaft.lineTo(c, c - 8);
    QPainterPath head;
    head.moveTo(c, c - 20);
    head.lineTo(c + 9, c - 5);
    head.lineTo(c - 9, c - 5);
    head.closeSubpath();
    p.setBrush(Qt::NoBrush);
    p.setPen(QPen(halo, 9, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.drawPath(shaft);
    p.setPen(QPen(halo, 5, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.setBrush(halo);
    p.drawPath(head);
    p.setBrush(Qt::NoBrush);
    p.setPen(QPen(ink, 3.5, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.drawPath(shaft);
    p.setPen(QPen(ink, 1, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.setBrush(ink);
    p.drawPath(head);
    p.end();
    return saveIcon(image, name);
}
