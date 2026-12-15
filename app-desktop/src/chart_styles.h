// Turns a chart's generated style (<name>.style.json next to <name>.mbtiles) into one
// MapLibre can load: fills in where the tiles and fonts are, and saves it as a file.
// QML calls prepare() again whenever the core reports a rebuilt chart set (FR-CHM-002).
#pragma once

#include <QColor>
#include <QHash>
#include <QJsonObject>
#include <QObject>
#include <QtQml/qqmlregistration.h>
#include <QString>
#include <QStringList>
#include <QVariantMap>

struct PreparedStyle {
    QString url;           // where MapLibre loads the style from; empty on failure
    QJsonObject metadata;  // the style's "metadata" (chart contours, bounds, ...)
    QVariantList layers;   // its layers, in order: [{id, type}]
};

// `chart` empty: the built-in OSM test style with <tilesDir>/puget-sound.mbtiles. Fonts are
// always under <dataDir>/fonts. `hide`: style layer id prefixes to leave out (--hide).
PreparedStyle prepareStyle(const QString &dataDir, const QString &tilesDir, const QString &chart,
                           const QStringList &hide = {});

// The world map alone, for when there are no charts at all yet (fonts from <dataDir>/fonts).
PreparedStyle blankStyle(const QString &dataDir);

class ChartStyles : public QObject {
    Q_OBJECT
    // A type QML knows, so `core.x` is checked when built; made in main.cpp.
    QML_ELEMENT
    QML_UNCREATABLE("Made by main.cpp")
public:
    ChartStyles(QString dataDir, QString chartsDir, QObject *parent = nullptr)
        : QObject(parent), m_dataDir(std::move(dataDir)), m_chartsDir(std::move(chartsDir)) {}

    // Chart `name` from the charts folder, e.g. "chartset-3": {url, contours, bounds}, or
    // an empty map if it can't be loaded.
    Q_INVOKABLE QVariantMap prepare(const QString &name) const;

    // Day, dusk and night (FR-CHT-005), by the core's rules (enc::palette).
    // A day colour in `palette`; `keep` for dark surfaces and accents (see Theme.qml).
    // "#rrggbb", or "#aarrggbb" when it isn't opaque (QML's form).
    Q_INVOKABLE QString colour(const QColor &day, const QString &palette, bool keep) const;
    // How the depth layers look for these settings, by the core's rules (chartcore::looks::
    // depth_restyle, shared with Android): {layer id: {"paint": {..}, "layout": {..}}}, its
    // colours in `palette` (the chart's). `contours`: the chart's, as prepare() gives them.
    // `hasTide`: soundings and drying areas with the tide's `tideM` added (FR-ENV-004).
    Q_INVOKABLE QVariantMap depthLooks(const QVariantList &contours, const QString &unit, double safetyDepth,
                                       bool hasTide, double tideM, const QString &palette) const;
    // A prepared (day) style's URL in `palette`: the same style with every colour converted,
    // saved next to it. Day: the URL as it is.
    Q_INVOKABLE QString repaint(const QString &url, const QString &palette);
    // The own-ship arrow in these colours, as an image file for MapLibre.
    Q_INVOKABLE QString boatIcon(const QColor &fill, const QColor &outline, const QString &name) const;
    // Another ship (FR-DAT-010): a narrow triangle pointing up, as ECDIS draws an AIS target
    // (IEC 62288); `lost` crosses it out.
    Q_INVOKABLE QString shipIcon(const QColor &fill, const QColor &outline, const QString &name, bool lost) const;
    // A rescue beacon (AIS-SART, MOB, EPIRB): a circle with a cross, as ECDIS draws one.
    Q_INVOKABLE QString beaconIcon(const QColor &ink, const QColor &outline, const QString &name) const;
    // A marker (FR-NAV-014): a round badge in `fill` ringed in `outline`, with `kind`'s picture
    // in `ink`: marker, fish, crab_pot, rock, obstruction, anchorage, favorite, dive.
    Q_INVOKABLE QString markerIcon(const QString &kind, const QColor &fill, const QColor &ink, const QColor &outline,
                                   const QString &name) const;
    // An AIS aid to navigation (Chart No. 1 S 17-18): `symbol` as the core's map_ships.rs aton_symbol gives it.
    Q_INVOKABLE QString atonIcon(const QString &symbol, const QColor &magenta, const QColor &outline,
                                 const QString &name) const;
    // A tidal current arrow pointing east, `length` image pixels long, its tail at the left edge's
    // middle (FR-ENV-002), as an image file for MapLibre: always the same thickness, so only the
    // length says the speed. Solid (`fill` with a light outline), or hollow (a light `fill` with the
    // colour as the outline: a direction with no speed promised).
    Q_INVOKABLE QString currentIcon(const QColor &fill, const QColor &outline, const QString &name, int length) const;
    // A small triangle for inside an arrowhead (FR-ENV-002): pointing east (the way the arrow
    // points, so the current is building), or west (back toward the tail: easing). Centered.
    Q_INVOKABLE QString currentMarkIcon(const QColor &colour, const QString &name, bool forward) const;
    // The same arrow with a head at each end, centered, for slack: the water runs along this line,
    // and neither way now.
    Q_INVOKABLE QString currentSlackIcon(const QColor &fill, const QColor &outline, const QString &name, int length) const;
    // A wind barb (FR-ENV-003, ADR-0010 §2) for `knots` (a multiple of 5; 0: calm, a circle), as
    // an image file for MapLibre, drawn at 2x: the station at the middle, the staff pointing up
    // (a wind from the north; the map turns it), feathers at its end on the right (on the left
    // for the southern hemisphere, `south`): a pennant 50 kn, a full feather 10, a half 5. In
    // `ink` with a `halo` around it, so it reads over any chart colour.
    Q_INVOKABLE QString windBarbIcon(const QColor &ink, const QColor &halo, const QString &name, int knots,
                                     bool south) const;
    // The wind's direction for the color shading's arrows (FR-ENV-003): an
    // arrow pointing up (the way a north wind blows is south, so the map turns it by where the
    // wind comes from + 180), drawn at 2x in `ink` with a `halo`.
    Q_INVOKABLE QString windArrowIcon(const QColor &ink, const QColor &halo, const QString &name) const;
    // The color shading (FR-ENV-003): the core's speeds (CoreBridge::
    // windSpeeds' `data`, `cols` by `rows`) as bands of color, one each `knotsPerBand` (5 kn, or
    // 5 mph or 10 km/h in knots), not blended, in `palette`, nearly solid, as a PNG for MapLibre's
    // image source; its URL, or the clear picture's when there's nothing to show. Each call
    // writes a new file (MapLibre loads a picture again only for a new URL) and removes older ones.
    Q_INVOKABLE QString windColors(const QByteArray &speeds, int cols, int rows, const QString &palette,
                                   double knotsPerBand);
    // A clear 1x1 picture: the color shading with no wind.
    Q_INVOKABLE QString windColorsNone() const;
    // The bands' colors in `palette`, slowest first (the last is that speed and up), for the key.
    Q_INVOKABLE QStringList windScale(const QString &palette) const;
    // Chart symbol `key` (e.g. "mk-buoy-lateral-4-4-0-0") of chart set `chartset` in
    // `palette`, from its 2x sprite: {url, x, y, width, height} in the image's pixels, for an
    // Image's sourceClipRect (shown at half size). Empty if the sprite doesn't have it.
    Q_INVOKABLE QVariantMap symbol(const QString &chartset, const QString &key, const QString &palette);

private:
    QString m_dataDir;
    QString m_chartsDir;
    // colour()'s answers, keyed by the day colour (argb), keep and palette: a palette change
    // re-runs about 950 colour bindings at once. GUI thread only.
    mutable QHash<quint64, QString> m_colours;
    QHash<QString, QString> m_repainted;  // "<url> <palette>" -> url
    QHash<QString, QJsonObject> m_sprites;  // sprite JSON path -> its index
    QHash<QString, QList<QRgb>> m_windColors;  // palette -> the bands' colors
    int m_windSeq = 0;
};
