#include "chart_styles.h"
#include "run_files.h"

#include <QDir>
#include <QFile>
#include <QImage>
#include <QJsonArray>
#include <QJsonDocument>
#include <QRegularExpression>
#include <QUrl>
#include <QtMath>

#include "chartcore_cxx/lib.h"  // palette_rgb, palette_style, depth_restyle (core/chartcore-ffi)
#include "chart_styles_parts.h"
#include "rust_text.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>
#include <numbers>
#include <vector>

using chartstyles::fileUrl;
using chartstyles::windColorsNoneUrl;

QString chartstyles::fileUrl(const QString &path) {
    // Not QUrl::fromLocalFile: on Windows that gives file:///C:/..., and MapLibre strips
    // only "file://", leaving "/C:/...", which isn't a Windows path. file://C:/... works,
    // and on Linux this still gives file:///home/...
    return QStringLiteral("file://") + QDir::fromNativeSeparators(path);
}

namespace {

// A file of the built-in world map (style/basemap) that MapLibre can load: it can't read Qt
// resources, so each is written out once per run. Not with QFile::copy: that keeps the
// resource's read-only flag, and on Windows the next run then can't replace the file.
QString basemapUrl(const QString &file) {
    const QString path = runFile(file);
    QFile in(QStringLiteral(":/basemap/") + file);
    QFile out(path);
    if (out.exists()) out.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner);  // an older copy's flag
    if (!in.open(QIODevice::ReadOnly) || !out.open(QIODevice::WriteOnly | QIODevice::Truncate) ||
        out.write(in.readAll()) < 0) {
        qWarning("Can't write %s: no world map", qPrintable(path));
        return QString();
    }
    return fileUrl(path);
}

// Add the world map just above the style's background (FR-ACQ-001): sea, land and the main
// cities, in full colour (the veil in Main.qml mutes the parts without charts), fading out between zoom 8 and 9. It's a rough outline, not for navigation,
// so past that, places with no chart stay plain grey; charts draw over it wherever they cover.
void addWorldMap(QJsonObject &root) {
    static const QString landUrl = basemapUrl(QStringLiteral("world-land.geojson"));
    static const QString placesUrl = basemapUrl(QStringLiteral("world-places.geojson"));
    // Natural Earth's land includes the lakes: without these, the Great Lakes would be land.
    static const QString lakesUrl = basemapUrl(QStringLiteral("world-lakes.geojson"));
    if (landUrl.isEmpty()) return;
    const QJsonArray fade{QStringLiteral("interpolate"), QJsonArray{QStringLiteral("linear")},
                          QJsonArray{QStringLiteral("zoom")}, 8, 1, 9, 0};
    QJsonObject sources = root.value(QStringLiteral("sources")).toObject();
    sources.insert(QStringLiteral("world-land"),
                   QJsonObject{{QStringLiteral("type"), QStringLiteral("geojson")}, {QStringLiteral("data"), landUrl}});
    if (!lakesUrl.isEmpty())
        sources.insert(QStringLiteral("world-lakes"),
                       QJsonObject{{QStringLiteral("type"), QStringLiteral("geojson")}, {QStringLiteral("data"), lakesUrl}});
    if (!placesUrl.isEmpty())
        sources.insert(QStringLiteral("world-places"), QJsonObject{{QStringLiteral("type"), QStringLiteral("geojson")},
                                                                   {QStringLiteral("data"), placesUrl}});
    root.insert(QStringLiteral("sources"), sources);

    const QJsonObject sea{
        {QStringLiteral("id"), QStringLiteral("world-sea")},
        {QStringLiteral("type"), QStringLiteral("background")},
        {QStringLiteral("maxzoom"), 9},
        {QStringLiteral("paint"),
         QJsonObject{{QStringLiteral("background-color"), QStringLiteral("#a6cbe6")}, {QStringLiteral("background-opacity"), fade}}},
    };
    const QJsonObject land{
        {QStringLiteral("id"), QStringLiteral("world-land")},
        {QStringLiteral("type"), QStringLiteral("fill")},
        {QStringLiteral("source"), QStringLiteral("world-land")},
        {QStringLiteral("maxzoom"), 9},
        {QStringLiteral("paint"), QJsonObject{{QStringLiteral("fill-color"), QStringLiteral("#efe2bf")},
                                              {QStringLiteral("fill-outline-color"), QStringLiteral("#b8a77c")},
                                              {QStringLiteral("fill-opacity"), fade}}},
    };
    QJsonArray layers = root.value(QStringLiteral("layers")).toArray();
    const bool hasBackground = !layers.isEmpty() && layers.first().toObject().value(QStringLiteral("type")) ==
                                                         QStringLiteral("background");
    const qsizetype at = hasBackground ? 1 : 0;
    layers.insert(at, sea);
    layers.insert(at + 1, land);
    qsizetype next = at + 2;
    if (!lakesUrl.isEmpty()) {
        // Water, like the sea, with the land's outline.
        layers.insert(next++, QJsonObject{
            {QStringLiteral("id"), QStringLiteral("world-lakes")},
            {QStringLiteral("type"), QStringLiteral("fill")},
            {QStringLiteral("source"), QStringLiteral("world-lakes")},
            {QStringLiteral("maxzoom"), 9},
            {QStringLiteral("paint"), QJsonObject{{QStringLiteral("fill-color"), QStringLiteral("#a6cbe6")},
                                                  {QStringLiteral("fill-outline-color"), QStringLiteral("#b8a77c")},
                                                  {QStringLiteral("fill-opacity"), fade}}},
        });
        // The big lakes' names (scalerank 0-2: the Great Lakes, Victoria, Baikal, ...), so they
        // can be found zoomed out.
        if (root.contains(QStringLiteral("glyphs")))
            layers.insert(next++, QJsonObject{
                {QStringLiteral("id"), QStringLiteral("world-lake-names")},
                {QStringLiteral("type"), QStringLiteral("symbol")},
                {QStringLiteral("source"), QStringLiteral("world-lakes")},
                {QStringLiteral("minzoom"), 3},
                {QStringLiteral("maxzoom"), 9},
                {QStringLiteral("filter"), QJsonArray{QStringLiteral("<="), QJsonArray{QStringLiteral("get"), QStringLiteral("scalerank")}, 2}},
                {QStringLiteral("layout"),
                 QJsonObject{{QStringLiteral("text-field"), QJsonArray{QStringLiteral("get"), QStringLiteral("name")}},
                             {QStringLiteral("text-font"), QJsonArray{QStringLiteral("Noto Sans Italic")}},
                             {QStringLiteral("text-size"), 12},
                             {QStringLiteral("symbol-sort-key"), QJsonArray{QStringLiteral("get"), QStringLiteral("scalerank")}}}},
                {QStringLiteral("paint"), QJsonObject{{QStringLiteral("text-color"), QStringLiteral("#2f5f8a")},
                                                      {QStringLiteral("text-halo-color"), QStringLiteral("#d8e8f4")},
                                                      {QStringLiteral("text-halo-width"), 1.2},
                                                      {QStringLiteral("text-opacity"), fade}}},
            });
    }
    // City names, more important cities placed first (Natural Earth's scalerank: 0 = most).
    if (!placesUrl.isEmpty() && root.contains(QStringLiteral("glyphs"))) {
        const QJsonObject places{
            {QStringLiteral("id"), QStringLiteral("world-places")},
            {QStringLiteral("type"), QStringLiteral("symbol")},
            {QStringLiteral("source"), QStringLiteral("world-places")},
            {QStringLiteral("minzoom"), 2},
            {QStringLiteral("maxzoom"), 9},
            {QStringLiteral("layout"),
             QJsonObject{{QStringLiteral("text-field"), QJsonArray{QStringLiteral("get"), QStringLiteral("name")}},
                         {QStringLiteral("text-font"), QJsonArray{QStringLiteral("Noto Sans Regular")}},
                         {QStringLiteral("text-size"), 12},
                         {QStringLiteral("symbol-sort-key"), QJsonArray{QStringLiteral("get"), QStringLiteral("scalerank")}}}},
            {QStringLiteral("paint"), QJsonObject{{QStringLiteral("text-color"), QStringLiteral("#4f4637")},
                                                  {QStringLiteral("text-halo-color"), QStringLiteral("#f4f1ea")},
                                                  {QStringLiteral("text-halo-width"), 1.5},
                                                  {QStringLiteral("text-opacity"), fade}}},
        };
        layers.insert(next, places);
    }
    root.insert(QStringLiteral("layers"), layers);
}

// No fades: labels appear and go at once. MapLibre fades labels in and out for 300 ms each
// time it re-places them, which it does after every camera move; following a boat moves the
// camera every second, so the fades alone kept it drawing ~20 frames a second (NFR-PERF-004).
// A paper chart doesn't fade either.
void noTransitions(QJsonObject &root) {
    root.insert(QStringLiteral("transition"), QJsonObject{{QStringLiteral("duration"), 0}, {QStringLiteral("delay"), 0}});
}

// The shading's source and layer: over the land and water, under the chart's coastline (or,
// with no chart, its first text or symbol layer), so the shore shows through it; the app's
// own layers (boat, ships, arrows) are added after, over it all. While the colors show, the
// app hides the rest of the chart (ChartView.qml, windPlain). With it, "wind-coast": the world
// map's shoreline drawn over the colors, for zoomed out where the chart's isn't; hidden
// until then. Two of each, "wind-colors-a" and "-b", which take turns (ChartView.qml): a new picture
// loads into the one not shown, so the old one never shows at the new one's place. Clear
// pictures until the app sets its own.
void addWindColors(QJsonObject &root) {
    const QString none = windColorsNoneUrl();
    if (none.isEmpty()) return;
    QJsonObject sources = root.value(QStringLiteral("sources")).toObject();
    for (const QString &id : {QStringLiteral("wind-colors-a"), QStringLiteral("wind-colors-b")})
        sources.insert(id, QJsonObject{{QStringLiteral("type"), QStringLiteral("image")},
                                       {QStringLiteral("url"), none},
                                       {QStringLiteral("coordinates"),
                                        QJsonArray{QJsonArray{-180, 85}, QJsonArray{180, 85}, QJsonArray{180, -85},
                                                   QJsonArray{-180, -85}}}});
    root.insert(QStringLiteral("sources"), sources);
    QJsonArray layers = root.value(QStringLiteral("layers")).toArray();
    qsizetype at = -1, firstSymbol = -1;
    for (qsizetype i = 0; i < layers.size() && at < 0; ++i) {
        const QJsonObject layer = layers.at(i).toObject();
        if (layer.value(QStringLiteral("id")) == QStringLiteral("coalne")) at = i;
        else if (firstSymbol < 0 && layer.value(QStringLiteral("type")) == QStringLiteral("symbol")) firstSymbol = i;
    }
    if (at < 0) at = firstSymbol >= 0 ? firstSymbol : layers.size();
    for (const QString &id : {QStringLiteral("wind-colors-b"), QStringLiteral("wind-colors-a")})
        layers.insert(at, QJsonObject{
            {QStringLiteral("id"), id},
            {QStringLiteral("type"), QStringLiteral("raster")},
            {QStringLiteral("source"), id},
            {QStringLiteral("paint"), QJsonObject{{QStringLiteral("raster-resampling"), QStringLiteral("linear")},
                                                  {QStringLiteral("raster-fade-duration"), 0}}},
        });
    at += 1;
    if (sources.contains(QStringLiteral("world-land")))
        layers.insert(at + 1, QJsonObject{
            {QStringLiteral("id"), QStringLiteral("wind-coast")},
            {QStringLiteral("type"), QStringLiteral("line")},
            {QStringLiteral("source"), QStringLiteral("world-land")},
            // Only zoomed far out: past that the charts' own shore is drawn, and the world map's
            // rougher one beside it reads as a second coast.
            {QStringLiteral("maxzoom"), 6},
            {QStringLiteral("layout"), QJsonObject{{QStringLiteral("visibility"), QStringLiteral("none")}}},
            {QStringLiteral("paint"), QJsonObject{{QStringLiteral("line-color"), QStringLiteral("#4d4031")},
                                                  {QStringLiteral("line-width"), 1}}},
        });
    root.insert(QStringLiteral("layers"), layers);
}

// Save a finished style where MapLibre can load it, under a name of its own: MapLibre only
// reloads when the style URL changes.
PreparedStyle save(const QString &style, const QString &name) {
    const QString out = runFile(QStringLiteral("style-") + name + QStringLiteral(".json"));
    QFile file(out);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate) || file.write(style.toUtf8()) < 0) {
        qCritical("Can't write %s", qPrintable(out));
        return {};
    }
    const QJsonObject root = QJsonDocument::fromJson(style.toUtf8()).object();
    QVariantList layers;
    for (const auto &l : root.value(QStringLiteral("layers")).toArray()) {
        const QJsonObject layer = l.toObject();
        layers << QVariantMap{{QStringLiteral("id"), layer.value(QStringLiteral("id")).toString()},
                              {QStringLiteral("type"), layer.value(QStringLiteral("type")).toString()}};
    }
    return {fileUrl(out),
            root.value(QStringLiteral("metadata")).toObject(), layers};
}

}  // namespace

PreparedStyle prepareStyle(const QString &dataDir, const QString &tilesDir, const QString &chart,
                           const QStringList &hide) {
    // MapLibre wants forward slashes, also on Windows ("mbtiles://C:/...").
    const QString data = QDir::fromNativeSeparators(QDir(dataDir).absolutePath());
    const QString dir = QDir::fromNativeSeparators(QDir(tilesDir).absolutePath());
    const QString tiles = chart.isEmpty() ? QStringLiteral("puget-sound") : chart;
    if (!QFile::exists(dir + u'/' + tiles + QStringLiteral(".mbtiles"))) {
        qWarning("No %s.mbtiles in %s", qPrintable(tiles), qPrintable(dir));
        return {};
    }
    QFile templ(chart.isEmpty() ? QStringLiteral(":/styles/osm-basic.json")
                                : dir + u'/' + chart + QStringLiteral(".style.json"));
    if (!templ.open(QIODevice::ReadOnly)) {
        qWarning("Can't read the style %s", qPrintable(templ.fileName()));
        return {};
    }
    // MapLibre only accepts an mbtiles:// path that starts with '/' (its absolute-path
    // check is Unix-only unless built with USE_STD_FILESYSTEM). On Windows, drop the
    // drive letter: "/dev/..." means "on the current drive" there, which main.cpp makes the
    // charts' drive. Only a --chart or --bench map from another drive than the charts fails.
    QString mbtilesDir = dir;
#ifdef Q_OS_WIN
    if (mbtilesDir.size() > 2 && mbtilesDir[1] == u':') {
        if (QDir::currentPath().left(2).compare(mbtilesDir.left(2), Qt::CaseInsensitive) != 0) {
            qCritical("On Windows the map data must be on the current drive (%s)", qPrintable(QDir::currentPath().left(2)));
            return {};
        }
        mbtilesDir = mbtilesDir.mid(2);
    }
#endif
    QString style = QString::fromUtf8(templ.readAll());
    // The OSM test style keeps its tiles in the data folder too ({DATA_DIR}).
    style.replace(QStringLiteral("{DATA_DIR}"), data);
    style.replace(QStringLiteral("{TILES_DIR}"), mbtilesDir);
    // The chart set's symbol sprites sit next to its tiles (enc::compile::write_sprites).
    style.replace(QStringLiteral("{CHARTS_DIR}"), dir);

    QJsonObject root = QJsonDocument::fromJson(style.toUtf8()).object();
    // Charts get the world map around and under them; the OSM test map has its own land.
    if (!chart.isEmpty()) addWorldMap(root);
    addWindColors(root);
    noTransitions(root);

    // --hide: drop layers whose id starts with any of the given prefixes, to measure
    // what each part of the style costs (e.g. --hide road-name,place,poi for labels).
    if (!hide.isEmpty()) {
        QJsonArray kept;
        for (const auto &layer : root.value(QStringLiteral("layers")).toArray()) {
            const QString id = layer.toObject().value(QStringLiteral("id")).toString();
            const bool drop = std::any_of(hide.begin(), hide.end(), [&](const QString &p) { return id.startsWith(p); });
            if (!drop) kept.append(layer);
        }
        std::printf("style: %lld of %lld layers kept\n", static_cast<long long>(kept.size()),
                    static_cast<long long>(root.value(QStringLiteral("layers")).toArray().size()));
        root.insert(QStringLiteral("layers"), kept);
    }
    return save(QString::fromUtf8(QJsonDocument(root).toJson(QJsonDocument::Compact)), tiles);
}

PreparedStyle blankStyle(const QString &dataDir) {
    // Grey like a chart's background: "no chart here"; the world map fills in when zoomed out.
    QJsonObject root = QJsonDocument::fromJson(R"({"version":8,"sources":{},"layers":[)"
                                               R"({"id":"background","type":"background",)"
                                               R"("paint":{"background-color":"#d3d6d9"}}]})")
                           .object();
    // Fonts for the city names, as in the chart styles.
    root.insert(QStringLiteral("glyphs"),
                fileUrl(QDir(dataDir).absolutePath()) + QStringLiteral("/fonts/{fontstack}/{range}.pbf"));
    addWorldMap(root);
    addWindColors(root);
    noTransitions(root);
    return save(QString::fromUtf8(QJsonDocument(root).toJson(QJsonDocument::Compact)), QStringLiteral("blank"));
}

QVariantMap ChartStyles::prepare(const QString &name) const {
    const PreparedStyle style = prepareStyle(m_dataDir, m_chartsDir, name);
    if (style.url.isEmpty()) return {};
    return {
        {QStringLiteral("url"), style.url},
        {QStringLiteral("contours"), style.metadata.value(QStringLiteral("chartplotter:contours")).toVariant()},
        {QStringLiteral("bounds"), style.metadata.value(QStringLiteral("chartplotter:bounds")).toVariant()},
        // What the chart set was compiled as (enc::compile::FORMAT), for bug reports.
        {QStringLiteral("format"), style.metadata.value(QStringLiteral("chartplotter:format")).toVariant()},
        // Its layers ([{id, type}]), for hiding the chart while the wind's colors show.
        {QStringLiteral("layers"), style.layers},
    };
}

QString ChartStyles::colour(const QColor &day, const QString &palette, bool keep) const {
    // The core's palettes (Palette in core/enc/src/palette.rs); any other name isn't cached.
    static const QStringList palettes{QStringLiteral("day"), QStringLiteral("dusk"), QStringLiteral("night"),
                                      QStringLiteral("dark")};
    const qsizetype index = palettes.indexOf(palette);
    const quint64 key = quint64(day.rgba()) | (quint64(keep) << 32) | (quint64(index + 1) << 33);
    if (index >= 0) {
        const auto found = m_colours.constFind(key);
        if (found != m_colours.cend()) return *found;
    }
    const QByteArray p = palette.toUtf8();
    const quint32 rgb = chartcore::palette_rgb(day.rgb() & 0xffffffu, toRust(p), keep);
    QColor out = QColor::fromRgb(static_cast<QRgb>(rgb));
    out.setAlpha(day.alpha());
    const QString name = out.name(day.alpha() == 255 ? QColor::HexRgb : QColor::HexArgb);
    if (index >= 0) m_colours.insert(key, name);
    return name;
}

QVariantMap ChartStyles::depthLooks(const QVariantList &contours, const QString &unit, double safetyDepth,
                                    bool hasTide, double tideM, const QString &palette) const {
    const QByteArray style =
        QJsonDocument(QJsonObject{{QStringLiteral("metadata"),
                                   QJsonObject{{QStringLiteral("chartplotter:contours"), QJsonArray::fromVariantList(contours)}}}})
            .toJson(QJsonDocument::Compact);
    const QByteArray u = unit.toUtf8();
    const rust::String looks = chartcore::depth_restyle(toRust(style),
                                                        toRust(u),
                                                        safetyDepth, hasTide, tideM);
    // Every "#rrggbb" in it is a day colour: into the palette, as Theme.m does.
    QString json = fromRust(looks);
    if (palette != QStringLiteral("day")) {
        static const QRegularExpression hex(QStringLiteral("\"#([0-9a-fA-F]{6})\""));
        const QByteArray p = palette.toUtf8();
        QString out;
        qsizetype from = 0;
        for (auto it = hex.globalMatch(json); it.hasNext();) {
            const QRegularExpressionMatch m = it.next();
            const quint32 rgb = chartcore::palette_rgb(m.captured(1).toUInt(nullptr, 16),
                                                       toRust(p), false);
            out += QStringView(json).mid(from, m.capturedStart() - from);
            out += u'"' + QColor::fromRgb(static_cast<QRgb>(rgb)).name(QColor::HexRgb) + u'"';
            from = m.capturedEnd();
        }
        out += QStringView(json).mid(from);
        json = out;
    }
    return QJsonDocument::fromJson(json.toUtf8()).object().toVariantMap();
}

QString ChartStyles::repaint(const QString &url, const QString &palette) {
    if (url.isEmpty() || palette == QStringLiteral("day")) return url;
    const QString key = url + u' ' + palette;
    if (const auto found = m_repainted.constFind(key); found != m_repainted.cend()) return *found;

    // Our styles are files we saved ("file://" + path; see save()).
    QString path = url;
    path.remove(0, QStringLiteral("file://").size());
    QFile in(path);
    if (!in.open(QIODevice::ReadOnly)) {
        qWarning("Can't read %s for the %s colours", qPrintable(path), qPrintable(palette));
        return url;
    }
    // The symbols of this palette: the compiler draws a sprite for each (-sprite-day,
    // -sprite-dusk, -sprite-night).
    const QByteArray json = in.readAll().replace("-sprite-day", "-sprite-" + palette.toUtf8());
    const QByteArray p = palette.toUtf8();
    QString repainted;
    try {
        const rust::String out = chartcore::palette_style(toRust(json),
                                                          toRust(p));
        repainted = fromRust(out);
    } catch (const rust::Error &e) {
        qWarning("Can't repaint %s: %s", qPrintable(path), e.what());
        return url;
    }
    // Next to the day one, under a name of its own (MapLibre reloads only for a new URL).
    QString outPath = path;
    outPath.replace(QStringLiteral(".json"), u'-' + palette + QStringLiteral(".json"));
    QFile out(outPath);
    if (!out.open(QIODevice::WriteOnly | QIODevice::Truncate) || out.write(repainted.toUtf8()) < 0) {
        qWarning("Can't write %s", qPrintable(outPath));
        return url;
    }
    const QString result = fileUrl(outPath);
    m_repainted.insert(key, result);
    return result;
}

QVariantMap ChartStyles::symbol(const QString &chartset, const QString &key, const QString &palette) {
    if (chartset.isEmpty() || key.isEmpty()) return {};
    // enc::compile::sprite_name: "<chart set>-sprite-<palette>", then "@2x.json" / "@2x.png".
    const QString base = QDir(m_chartsDir).filePath(chartset + QStringLiteral("-sprite-") + palette + QStringLiteral("@2x"));
    const QString jsonPath = base + QStringLiteral(".json");
    auto found = m_sprites.constFind(jsonPath);
    if (found == m_sprites.cend()) {
        QFile in(jsonPath);
        const QJsonObject index = in.open(QIODevice::ReadOnly) ? QJsonDocument::fromJson(in.readAll()).object() : QJsonObject();
        found = m_sprites.insert(jsonPath, index);
    }
    const QJsonObject s = found->value(key).toObject();
    if (s.isEmpty()) return {};
    return {
        {QStringLiteral("url"), QUrl::fromLocalFile(base + QStringLiteral(".png")).toString()},
        {QStringLiteral("x"), s.value(QStringLiteral("x")).toInt()},
        {QStringLiteral("y"), s.value(QStringLiteral("y")).toInt()},
        {QStringLiteral("width"), s.value(QStringLiteral("width")).toInt()},
        {QStringLiteral("height"), s.value(QStringLiteral("height")).toInt()},
    };
}
