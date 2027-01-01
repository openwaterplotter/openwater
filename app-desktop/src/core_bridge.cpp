#include "core_bridge.h"

#include <QClipboard>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QGuiApplication>
#include <QJSValue>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkInformation>
#include <QDirIterator>
#include <QFileInfo>
#include <QStandardPaths>
#include <QStorageInfo>
#include <QTimeZone>

#include <algorithm>

#include "rust_text.h"
#ifdef Q_OS_WIN
#define NOMINMAX
#include <windows.h>
#endif

namespace {

// How often the shell reads the core's state. The core works out ages and staleness at
// each read, so this is also how quickly "stale" shows. Each read parses the whole state, which
// grows with the ships in view (their GeoJSON) and the settings; only the parts that changed
// signal QML. What it was measured to cost on the Pi: ADR-0005's consequences.
constexpr int PollIntervalMs = 100;

// How long a setting changed from QML is shown over the core's own value at most (readSettings).
// The core applies a change within a poll or two; one it refuses is never applied.
constexpr qint64 PendingSettingMs = 3000;

const QString EmptyCollection = QStringLiteral(R"({"type":"FeatureCollection","features":[]})");

// Keeps `now` in `seen` and says whether it differed. QJsonValue compares deeply, so no part of
// the state is written back out as text only to be compared.
bool changed(QJsonValue &seen, const QJsonValue &now) {
    if (seen == now) return false;
    seen = now;
    return true;
}

}  // namespace

CoreBridge::CoreBridge(QObject *parent)
    : QObject(parent),
      m_core(chartcore::start()),  // throws rust::Error if the core can't start
      m_ownShip(EmptyCollection),
      m_ships(EmptyCollection),
      m_chartsVeil(EmptyCollection) {
    const rust::String schema = m_core->settings_schema_json();
    m_settingsSchema = QJsonDocument::fromJson(bytesFromRust(schema))
                           .object()
                           .value(QStringLiteral("settings"))
                           .toArray()
                           .toVariantList();
    connect(&m_timer, &QTimer::timeout, this, &CoreBridge::poll);
    // The alarm's notification (alarm_notice.h): Silence silences, Show brings the window.
    connect(&m_alarmNotice, &AlarmNotice::silenceRequested, this, &CoreBridge::alarmsSilence);
    connect(&m_alarmNotice, &AlarmNotice::showRequested, this, &CoreBridge::showWindowRequested);
    m_timer.start(PollIntervalMs);
    watchInternet();
}

void CoreBridge::stop() {
    m_timer.stop();
    // The Box taken back from m_core and dropped at once.
    rust::Box<chartcore::Core>::from_raw(m_core.into_raw());
}

// Whether the internet connection is metered (FR-ACQ-006): Windows says so for a phone's
// hotspot or a connection set as metered,
// NetworkManager on Linux likewise. The core then holds back what downloads by itself, and the
// app asks before what's asked for (metered.rs). Without a backend that knows, nothing is metered.
void CoreBridge::watchInternet() {
    if (!QNetworkInformation::loadBackendByFeatures(QNetworkInformation::Feature::Metered)) return;
    QNetworkInformation *info = QNetworkInformation::instance();
    if (!info) return;
    const auto tell = [this, info] {
        const QString now = info->isMetered() ? QStringLiteral("metered") : QStringLiteral("unmetered");
        if (now == m_internetTold) return;
        m_internetTold = now;
        sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("device_internet")}, {QStringLiteral("internet"), now}});
    };
    connect(info, &QNetworkInformation::isMeteredChanged, this, tell);
    connect(info, &QNetworkInformation::reachabilityChanged, this, tell);
    tell();
}

void CoreBridge::meteredAnswer(const QString &how) {
    QJsonObject cmd = QJsonObject::fromVariantMap(m_meteredAsk);
    m_meteredAsk.clear();
    const bool yes = how == QStringLiteral("once") || how == QStringLiteral("always");
    const bool always = how == QStringLiteral("always");
    if (always) setSetting(QStringLiteral("downloads.metered"), true);
    // (`once` with Always too: the setting takes a moment.)
    const auto send = [this](QJsonObject c) {
        c.insert(QStringLiteral("once"), true);
        deliver(QJsonDocument(c).toJson(QJsonDocument::Compact));
    };
    if (yes && !cmd.isEmpty()) send(cmd);
    // The ones that waited: all of them, now allowed; else the next is asked about.
    if (always) {
        for (const QJsonObject &c : std::as_const(m_meteredWaiting)) send(c);
        m_meteredWaiting.clear();
    } else if (!m_meteredWaiting.isEmpty()) {
        m_meteredAsk = m_meteredWaiting.takeFirst().toVariantMap();
    }
    emit meteredAskChanged();
}

void CoreBridge::connectTcp(const QString &host, int port) {
    sendCommand(QJsonObject{
        {QStringLiteral("cmd"), QStringLiteral("connect_tcp")},
        {QStringLiteral("host"), host},
        {QStringLiteral("port"), port},
    });
}

void CoreBridge::chartsOpen(const QString &dir) {
    m_chartsDir = dir;
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("charts_open")}, {QStringLiteral("dir"), dir}});
}

void CoreBridge::chartsSetArea(double west, double south, double east, double north) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("charts_set_area")},
                            {QStringLiteral("west"), west},
                            {QStringLiteral("south"), south},
                            {QStringLiteral("east"), east},
                            {QStringLiteral("north"), north}});
}

void CoreBridge::chartsRefresh() { sendCommand(QStringLiteral(R"({"cmd":"charts_refresh"})")); }
void CoreBridge::chartsGet() { sendCommand(QStringLiteral(R"({"cmd":"charts_get"})")); }
void CoreBridge::chartsUpdateAll() { sendCommand(QStringLiteral(R"({"cmd":"charts_update_all"})")); }
void CoreBridge::chartsCancel() { sendCommand(QStringLiteral(R"({"cmd":"charts_cancel"})")); }

void CoreBridge::chartsMapView(double lat, double lon, double zoom) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("charts_map_view")},
                            {QStringLiteral("lat"), lat},
                            {QStringLiteral("lon"), lon},
                            {QStringLiteral("zoom"), zoom}});
}

void CoreBridge::chartsEnlarged(const QString &view, double lat, double lon, double zoom, double west, double south,
                                double east, double north) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("charts_enlarged")},
                            {QStringLiteral("view"), view},
                            {QStringLiteral("lat"), lat},
                            {QStringLiteral("lon"), lon},
                            {QStringLiteral("zoom"), zoom},
                            {QStringLiteral("west"), west},
                            {QStringLiteral("south"), south},
                            {QStringLiteral("east"), east},
                            {QStringLiteral("north"), north}});
}
void CoreBridge::chartsEnlargedClear(const QString &view) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("charts_enlarged_clear")}, {QStringLiteral("view"), view}});
}

void CoreBridge::aheadAck() { sendCommand(QStringLiteral(R"({"cmd":"ahead_ack"})")); }
void CoreBridge::alarmsSilence() { sendCommand(QStringLiteral(R"({"cmd":"alarms_silence"})")); }
void CoreBridge::alarmTestStart() { sendCommand(QStringLiteral(R"({"cmd":"alarm_test"})")); }
void CoreBridge::alarmTestStop() { sendCommand(QStringLiteral(R"({"cmd":"alarm_test_stop"})")); }
void CoreBridge::anchorDropHere() { sendCommand(QStringLiteral(R"({"cmd":"anchor_drop"})")); }
void CoreBridge::anchorDrop(double lat, double lon) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("anchor_drop")}, {QStringLiteral("lat"), lat},
                            {QStringLiteral("lon"), lon}});
}
void CoreBridge::anchorRaise() { sendCommand(QStringLiteral(R"({"cmd":"anchor_raise"})")); }
void CoreBridge::mobMark() { sendCommand(QStringLiteral(R"({"cmd":"mob_mark"})")); }
void CoreBridge::mobSilence() { sendCommand(QStringLiteral(R"({"cmd":"mob_silence"})")); }
void CoreBridge::mobCancel() { sendCommand(QStringLiteral(R"({"cmd":"mob_cancel"})")); }
void CoreBridge::mobUndo() { sendCommand(QStringLiteral(R"({"cmd":"mob_undo"})")); }
QVariantMap CoreBridge::zoneOffset(const QString &zone, double unixMs) const {
    auto found = m_zones.constFind(zone);
    if (found == m_zones.cend()) found = m_zones.insert(zone, QTimeZone(zone.toUtf8()));
    const QTimeZone &tz = *found;
    if (!tz.isValid()) return {{QStringLiteral("valid"), false}};
    const QDateTime at = QDateTime::fromMSecsSinceEpoch(qint64(unixMs), QTimeZone::UTC);
    return {{QStringLiteral("valid"), true}, {QStringLiteral("offset_s"), tz.offsetFromUtc(at)}};
}
QStringList CoreBridge::zoneNames() const {
    QStringList out;
    for (const QByteArray &id : QTimeZone::availableTimeZoneIds()) {
        // Only the place names ("Europe/Paris"), not the fixed offsets and abbreviations Qt also
        // lists ("UTC+05:30", "EST"): UTC is offered apart.
        if (id.contains('/') && !id.startsWith("Etc/") && !id.startsWith("SystemV/")) out << QString::fromUtf8(id);
    }
    out.sort();
    return out;
}
void CoreBridge::anchorMove(double lat, double lon) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("anchor_move")}, {QStringLiteral("lat"), lat},
                            {QStringLiteral("lon"), lon}});
}

void CoreBridge::chartsOfferDismiss() { sendCommand(QStringLiteral(R"({"cmd":"charts_offer_dismiss"})")); }

void CoreBridge::chartsRemoveArea() { sendCommand(QStringLiteral(R"({"cmd":"charts_remove_area"})")); }

void CoreBridge::chartsRemoveTitled(const QString &title) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("charts_remove_titled")}, {QStringLiteral("title"), title}});
}

void CoreBridge::settingsOpen(const QString &path) {
    m_settingsPath = path;
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("settings_open")}, {QStringLiteral("path"), path}});
}

void CoreBridge::setSetting(const QString &key, const QVariant &value) {
    // A list or object from QML (a dashboard) arrives as a JavaScript value, which
    // QJsonValue::fromVariant can't read: turned into plain variants first.
    const QVariant plain = value.canConvert<QJSValue>() ? value.value<QJSValue>().toVariant() : value;
    const QJsonValue json = QJsonValue::fromVariant(plain);
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("settings_set")},
                            {QStringLiteral("key"), key},
                            {QStringLiteral("value"), json}});
    // Shown at once, and over the core's value until the core has it (readSettings): a second
    // change before the next poll (a tile moved, then resized; two chart tiles saving their
    // views) then starts from this one instead of undoing it.
    m_pendingSettings.insert(key, {json, QDateTime::currentMSecsSinceEpoch() + PendingSettingMs});
    m_settings.insert(key, json.toVariant());
    emit settingsChanged();
}

void CoreBridge::resetSetting(const QString &key) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("settings_reset")}, {QStringLiteral("key"), key}});
}

void CoreBridge::explainAt(double lat, double lon, double zoom, double radiusM, const QString &station,
                           double stationM, double from, double to) {
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("explain_at")},
                        {QStringLiteral("lat"), lat},
                        {QStringLiteral("lon"), lon},
                        {QStringLiteral("zoom"), zoom},
                        {QStringLiteral("radius_m"), radiusM}};
    if (to > from) {
        command.insert(QStringLiteral("from"), from);
        command.insert(QStringLiteral("to"), to);
    }
    if (!station.isEmpty()) command.insert(QStringLiteral("station"), station);
    if (stationM > 0) command.insert(QStringLiteral("station_m"), stationM);
    sendCommand(command);
}

void CoreBridge::tideAt(double lat, double lon, const QString &station, double stationM, double from, double to) {
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("tide_at")},
                        {QStringLiteral("lat"), lat},
                        {QStringLiteral("lon"), lon},
                        {QStringLiteral("from"), from},
                        {QStringLiteral("to"), to}};
    if (!station.isEmpty()) command.insert(QStringLiteral("station"), station);
    if (stationM > 0) command.insert(QStringLiteral("station_m"), stationM);
    sendCommand(command);
}
void CoreBridge::tideClear() { sendCommand(QStringLiteral(R"({"cmd":"tide_clear"})")); }
void CoreBridge::clockShift(double seconds) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("clock_shift")}, {QStringLiteral("seconds"), seconds}});
}
void CoreBridge::routeLeave(double seconds) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("route_leave")}, {QStringLiteral("unix"), seconds}});
}
void CoreBridge::tideChart(const QString &view, double lat, double lon, const QString &station, bool detail,
                           double beforeH, double afterH) {
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("tide_chart")},
                        {QStringLiteral("view"), view},
                        {QStringLiteral("lat"), lat},
                        {QStringLiteral("lon"), lon}};
    if (!station.isEmpty()) command.insert(QStringLiteral("station"), station);
    if (detail) command.insert(QStringLiteral("detail"), true);
    if (detail && beforeH >= 0) command.insert(QStringLiteral("before_h"), beforeH);
    if (detail && afterH >= 0) command.insert(QStringLiteral("after_h"), afterH);
    sendCommand(command);
}
void CoreBridge::tideChartView(const QString &view, double lat, double lon, const QString &station, double zoom,
                               double west, double south, double east, double north) {
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("tide_chart")},
                        {QStringLiteral("view"), view},
                        {QStringLiteral("lat"), lat},
                        {QStringLiteral("lon"), lon},
                        {QStringLiteral("zoom"), zoom},
                        {QStringLiteral("west"), west},
                        {QStringLiteral("south"), south},
                        {QStringLiteral("east"), east},
                        {QStringLiteral("north"), north}};
    if (!station.isEmpty()) command.insert(QStringLiteral("station"), station);
    sendCommand(command);
}
void CoreBridge::tideChartClear(const QString &view) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("tide_chart_clear")}, {QStringLiteral("view"), view}});
}
void CoreBridge::viewClose(const QString &view) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("view_close")}, {QStringLiteral("view"), view}});
}
QString CoreBridge::tideStations() const {
    const rust::String stations = m_core->tide_stations_json();
    return fromRust(stations);
}
namespace {
// The user's units from the settings (unknown or missing: the core's defaults).
chartcore::UnitChoice unitChoice(const QVariantMap &settings) {
    const auto value = [&](const char *key) {
        const QByteArray utf8 = settings.value(QLatin1String(key)).toString().toUtf8();
        return rust::String(utf8.constData(), static_cast<std::size_t>(utf8.size()));
    };
    return chartcore::UnitChoice{value("units.depth"), value("units.speed"), value("units.fuel"),
                                 value("units.temperature"), value("units.pressure")};
}
}  // namespace

QString CoreBridge::unitText(const QString &what, double value) const {
    const QByteArray w = what.toUtf8();
    return fromRust(chartcore::unit_text(unitChoice(m_settings), toRust(w), value));
}
QString CoreBridge::settingText(const QString &key, const QString &unit, double value) const {
    const QByteArray k = key.toUtf8(), u = unit.toUtf8();
    return fromRust(chartcore::setting_text(unitChoice(m_settings), toRust(k), toRust(u), value));
}
double CoreBridge::settingStep(const QString &key, const QString &unit, double value, double direction,
                               double plainStep) const {
    const QByteArray k = key.toUtf8(), u = unit.toUtf8();
    return chartcore::setting_step(unitChoice(m_settings), toRust(k), toRust(u), value, direction, plainStep);
}
QVariantMap CoreBridge::shownValue(const QString &kind, const QString &path, double si) const {
    const QByteArray k = kind.toUtf8(), p = path.toUtf8();
    const chartcore::ShownValue s = chartcore::shown_value(unitChoice(m_settings), toRust(k), toRust(p), si);
    return {{QStringLiteral("text"), fromRust(s.text)},
            {QStringLiteral("unit"), fromRust(s.unit)},
            {QStringLiteral("side"), fromRust(s.side)}};
}
QVariantMap CoreBridge::unitLine(const QString &kind) const {
    const QByteArray k = kind.toUtf8();
    const chartcore::UnitLine l = chartcore::unit_line(unitChoice(m_settings), toRust(k));
    return {{QStringLiteral("factor"), l.factor},
            {QStringLiteral("offset"), l.offset},
            {QStringLiteral("symbol"), fromRust(l.symbol)}};
}
QString CoreBridge::dashCall(const QString &op, const QString &args) const {
    const QByteArray o = op.toUtf8(), a = args.toUtf8();
    return fromRust(chartcore::dash_call(toRust(o), toRust(a)));
}
QVariantList CoreBridge::graphPoints(const QString &path, int every) const {
    const QByteArray p = path.toUtf8();
    const rust::Vec<double> points = m_core->graph_points(toRust(p), static_cast<uint32_t>(std::max(0, every)));
    QVariantList out;
    out.reserve(static_cast<qsizetype>(points.size()));
    for (const double x : points) out.append(x);
    return out;
}
double CoreBridge::metresBetween(double lat1, double lon1, double lat2, double lon2) const {
    return chartcore::geo_between(lat1, lon1, lat2, lon2).metres;
}
QVariantList CoreBridge::movedBy(double lat, double lon, double bearing, double metres) const {
    const chartcore::GeoPoint p = chartcore::geo_moved(lat, lon, bearing, metres);
    return {p.lat, p.lon};
}
QString CoreBridge::settingsReport() const {
    const rust::String report = m_core->settings_report_json();
    return fromRust(report);
}
QByteArray CoreBridge::stateJson() const {
    const rust::String json = m_core->state_json();
    return bytesFromRust(json);
}
QString CoreBridge::tracksJson() const {
    const rust::String tracks = m_core->tracks_json();
    return fromRust(tracks);
}
QString CoreBridge::currentArrows(const QString &view) const {
    const QByteArray name = view.toUtf8();
    const rust::String arrows = m_core->current_arrows_json(toRust(name));
    return fromRust(arrows);
}
void CoreBridge::currentAt(double lat, double lon, double reachM, double from, double to) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("current_at")},
                            {QStringLiteral("lat"), lat},
                            {QStringLiteral("lon"), lon},
                            {QStringLiteral("reach_m"), reachM},
                            {QStringLiteral("from"), from},
                            {QStringLiteral("to"), to}});
}
void CoreBridge::currentClear() { sendCommand(QStringLiteral(R"({"cmd":"current_clear"})")); }
void CoreBridge::currentView(const QString &view, double lat, double lon, double reachM, double from, double to) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("current_view")},
                            {QStringLiteral("view"), view},
                            {QStringLiteral("lat"), lat},
                            {QStringLiteral("lon"), lon},
                            {QStringLiteral("reach_m"), reachM},
                            {QStringLiteral("from"), from},
                            {QStringLiteral("to"), to}});
}
void CoreBridge::currentsMap(const QString &view, double west, double south, double east, double north) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("currents_map")},
                            {QStringLiteral("view"), view},
                            {QStringLiteral("west"), west},
                            {QStringLiteral("south"), south},
                            {QStringLiteral("east"), east},
                            {QStringLiteral("north"), north}});
}
void CoreBridge::currentsMapClear(const QString &view) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("currents_map_clear")}, {QStringLiteral("view"), view}});
}
QString CoreBridge::windBarbs(const QString &view) const {
    const QByteArray name = view.toUtf8();
    const rust::String barbs = m_core->weather_barbs_json(toRust(name));
    return fromRust(barbs);
}
void CoreBridge::weatherDownload(double west, double south, double east, double north) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("weather_download")},
                            {QStringLiteral("west"), west},
                            {QStringLiteral("south"), south},
                            {QStringLiteral("east"), east},
                            {QStringLiteral("north"), north}});
}
void CoreBridge::weatherCancel() { sendCommand(QStringLiteral(R"({"cmd":"weather_cancel"})")); }
void CoreBridge::windMap(const QString &view, double west, double south, double east, double north, double zoom) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("weather_map")},
                            {QStringLiteral("view"), view},
                            {QStringLiteral("west"), west},
                            {QStringLiteral("south"), south},
                            {QStringLiteral("east"), east},
                            {QStringLiteral("north"), north},
                            {QStringLiteral("zoom"), zoom}});
}
QVariantMap CoreBridge::windSpeeds(const QString &view) const {
    const QVariantMap info = m_viewAnswers.value(view).toMap().value(QStringLiteral("windSpeeds")).toMap();
    if (info.isEmpty()) return {};
    const QByteArray name = view.toUtf8();
    const rust::Vec<std::uint8_t> bytes =
        m_core->weather_speeds(toRust(name));
    QVariantMap out = info;
    out.insert(QStringLiteral("data"),
               QByteArray(reinterpret_cast<const char *>(bytes.data()), static_cast<qsizetype>(bytes.size())));
    return out;
}

void CoreBridge::windMapClear(const QString &view) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("weather_map_clear")}, {QStringLiteral("view"), view}});
}
void CoreBridge::windAt(double lat, double lon, double atUnix) {
    QJsonObject c{{QStringLiteral("cmd"), QStringLiteral("wind_at")},
                  {QStringLiteral("lat"), lat},
                  {QStringLiteral("lon"), lon}};
    if (atUnix > 0) c.insert(QStringLiteral("at"), atUnix);
    sendCommand(c);
}
void CoreBridge::windAlongAsk(double lat, double lon) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("wind_along")},
                            {QStringLiteral("lat"), lat},
                            {QStringLiteral("lon"), lon}});
}
QVariantList CoreBridge::windAlong() const {
    const rust::String json = m_core->wind_along_json();
    return QJsonDocument::fromJson(bytesFromRust(json)).array().toVariantList();
}
void CoreBridge::windClear() { sendCommand(QStringLiteral(R"({"cmd":"wind_clear"})")); }

void CoreBridge::diagnostics(bool on) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("diagnostics")}, {QStringLiteral("on"), on}});
}

void CoreBridge::timeZoneSet(const QString &zone) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("time_zone_set")}, {QStringLiteral("zone"), zone}});
}
QVariantMap CoreBridge::timeZones() const {
    const rust::String zones = m_core->time_zones_json();
    return QJsonDocument::fromJson(bytesFromRust(zones)).object().toVariantMap();
}

void CoreBridge::wifiWatch(bool on) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("wifi_watch")}, {QStringLiteral("on"), on}});
}
void CoreBridge::connectionsFind() { sendCommand(QStringLiteral(R"({"cmd":"connections_find"})")); }
void CoreBridge::connectionsFindStop() { sendCommand(QStringLiteral(R"({"cmd":"connections_find_stop"})")); }
void CoreBridge::boatWifiTrust() { sendCommand(QStringLiteral(R"({"cmd":"boat_wifi_trust"})")); }
void CoreBridge::connectionAdd(const QString &host, int port, const QString &name,
                               const QString &kind) {
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("connection_add")},
                        {QStringLiteral("port"), port},
                        {QStringLiteral("name"), name}};
    if (!host.isEmpty()) command.insert(QStringLiteral("host"), host);
    // "signalk" for a Signal K server (FR-DAT-003); empty for NMEA 0183.
    if (!kind.isEmpty()) command.insert(QStringLiteral("kind"), kind);
    sendCommand(command);
}
void CoreBridge::connectionSet(const QString &id, const QVariantMap &changes) {
    QJsonObject command = QJsonObject::fromVariantMap(changes);
    command.insert(QStringLiteral("cmd"), QStringLiteral("connection_set"));
    command.insert(QStringLiteral("id"), id);
    sendCommand(command);
}
void CoreBridge::connectionMove(const QString &id, int by) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("connection_move")},
                            {QStringLiteral("id"), id},
                            {QStringLiteral("by"), by}});
}
void CoreBridge::connectionRemove(const QString &id) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("connection_remove")}, {QStringLiteral("id"), id}});
}
void CoreBridge::connectionAskAgain(const QString &id) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("connection_ask_again")}, {QStringLiteral("id"), id}});
}
void CoreBridge::connectionTrustServer(const QString &id) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("connection_trust_server")}, {QStringLiteral("id"), id}});
}
void CoreBridge::wifiScan() { sendCommand(QStringLiteral(R"({"cmd":"wifi_scan"})")); }
void CoreBridge::wifiConnect(const QString &ssid, const QString &password) {
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("wifi_connect")}, {QStringLiteral("ssid"), ssid}};
    if (!password.isEmpty()) command.insert(QStringLiteral("password"), password);
    sendCommand(command);
}
void CoreBridge::wifiForget(const QString &ssid) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("wifi_forget")}, {QStringLiteral("ssid"), ssid}});
}
void CoreBridge::wifiEnable(bool on) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("wifi_enable")}, {QStringLiteral("on"), on}});
}

void CoreBridge::routeAdd(double lat, double lon) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("route_add")}, {QStringLiteral("lat"), lat}, {QStringLiteral("lon"), lon}});
}
void CoreBridge::routeInsert(int index, double lat, double lon) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("route_insert")}, {QStringLiteral("index"), index},
                            {QStringLiteral("lat"), lat}, {QStringLiteral("lon"), lon}});
}
void CoreBridge::routeMove(int index, double lat, double lon) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("route_move")}, {QStringLiteral("index"), index},
                            {QStringLiteral("lat"), lat}, {QStringLiteral("lon"), lon}});
}
void CoreBridge::routeDelete(int index) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("route_delete")}, {QStringLiteral("index"), index}});
}
void CoreBridge::routeClear() { sendCommand(QStringLiteral(R"({"cmd":"route_clear"})")); }
void CoreBridge::routeFollow(bool on) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("route_follow")}, {QStringLiteral("on"), on}});
}
void CoreBridge::routeSave(int utcOffsetMin, const QString &name) {
    QJsonObject cmd{{QStringLiteral("cmd"), QStringLiteral("route_save")}, {QStringLiteral("utc_offset_min"), utcOffsetMin}};
    if (!name.isEmpty()) cmd.insert(QStringLiteral("name"), name);
    sendCommand(cmd);
}
void CoreBridge::routeSuggestName(int utcOffsetMin) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("route_suggest_name")}, {QStringLiteral("utc_offset_min"), utcOffsetMin}});
}
void CoreBridge::suggestRouteOpen(bool fromBoat, double lat, double lon) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("suggest_route_open")}, {QStringLiteral("from_boat"), fromBoat},
                            {QStringLiteral("lat"), lat}, {QStringLiteral("lon"), lon}});
}
void CoreBridge::suggestRoutePlan(double safetyDepth, double mastHeight, double marginM, bool avoidLanes) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("suggest_route_plan")},
                            {QStringLiteral("safety_depth"), safetyDepth}, {QStringLiteral("mast_height"), mastHeight},
                            {QStringLiteral("margin_m"), marginM}, {QStringLiteral("avoid_lanes"), avoidLanes}});
}
void CoreBridge::suggestRouteChange() { sendCommand(QStringLiteral(R"({"cmd":"suggest_route_change"})")); }
void CoreBridge::suggestRouteClose() { sendCommand(QStringLiteral(R"({"cmd":"suggest_route_close"})")); }
void CoreBridge::routeHazardAck(int id) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("route_hazard_ack")}, {QStringLiteral("id"), id}});
}
void CoreBridge::routeOpen(const QString &id) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("route_open")}, {QStringLiteral("id"), id}});
}
void CoreBridge::routeSavedRename(const QString &id, const QString &name) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("route_saved_rename")}, {QStringLiteral("id"), id},
                            {QStringLiteral("name"), name}});
}
void CoreBridge::routeSavedDelete(const QString &id) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("route_saved_delete")}, {QStringLiteral("id"), id}});
}
void CoreBridge::trackStart() { sendCommand(QStringLiteral(R"({"cmd":"track_start"})")); }
void CoreBridge::trackStop(int utcOffsetMin) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("track_stop")}, {QStringLiteral("utc_offset_min"), utcOffsetMin}});
}
void CoreBridge::trackShow(const QString &id, bool on) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("track_show")}, {QStringLiteral("id"), id}, {QStringLiteral("on"), on}});
}
void CoreBridge::trackRename(const QString &id, const QString &name) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("track_rename")}, {QStringLiteral("id"), id},
                            {QStringLiteral("name"), name}});
}
void CoreBridge::trackDelete(const QString &id) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("track_delete")}, {QStringLiteral("id"), id}});
}
void CoreBridge::importRead(const QUrl &file) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("import_read")}, {QStringLiteral("path"), file.toLocalFile()}});
}
void CoreBridge::importAdd(const QVariantList &routes, const QVariantList &tracks, const QVariantList &markers,
                           int utcOffsetMin) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("import_add")},
                            {QStringLiteral("routes"), QJsonArray::fromVariantList(routes)},
                            {QStringLiteral("tracks"), QJsonArray::fromVariantList(tracks)},
                            {QStringLiteral("markers"), QJsonArray::fromVariantList(markers)},
                            {QStringLiteral("utc_offset_min"), utcOffsetMin}});
}
void CoreBridge::importClose() { sendCommand(QStringLiteral(R"({"cmd":"import_close"})")); }
void CoreBridge::exportTo(const QUrl &file, const QVariantList &routes, const QVariantList &tracks,
                          const QVariantList &markers, const QVariantList &dashboards) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("export")},
                            {QStringLiteral("path"), file.toLocalFile()},
                            {QStringLiteral("routes"), QJsonArray::fromVariantList(routes)},
                            {QStringLiteral("tracks"), QJsonArray::fromVariantList(tracks)},
                            {QStringLiteral("markers"), QJsonArray::fromVariantList(markers)},
                            {QStringLiteral("dashboards"), QJsonArray::fromVariantList(dashboards)}});
}
QUrl CoreBridge::transferFolder() const {
    const QString chosen = m_settings.value(QStringLiteral("files.folder")).toString();
    if (!chosen.isEmpty() && QFileInfo(chosen).isDir())
        return QUrl::fromLocalFile(chosen);
    const QString dir =
        QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation) + QStringLiteral("/OpenWater");
    QDir().mkpath(dir);
    return QUrl::fromLocalFile(dir);
}
void CoreBridge::setTransferFolder(const QUrl &folder) {
    setSetting(QStringLiteral("files.folder"), folder.toLocalFile());
}
void CoreBridge::timerSet(double seconds) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("timer_set")}, {QStringLiteral("seconds"), seconds}});
}
void CoreBridge::timerStart() { sendCommand(QStringLiteral(R"({"cmd":"timer_start"})")); }
void CoreBridge::timerPause() { sendCommand(QStringLiteral(R"({"cmd":"timer_pause"})")); }
void CoreBridge::timerReset() { sendCommand(QStringLiteral(R"({"cmd":"timer_reset"})")); }
void CoreBridge::valueRangeReset(const QString &path) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("value_range_reset")}, {QStringLiteral("path"), path}});
}

void CoreBridge::pictureAdd(const QString &path) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("picture_add")}, {QStringLiteral("path"), path}});
}

void CoreBridge::placesWatch(bool on) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("places_watch")}, {QStringLiteral("on"), on},
                            {QStringLiteral("home"), QDir::homePath()},
                            {QStringLiteral("folder"), transferFolder().toLocalFile()}});
}
void CoreBridge::placeOpen(const QString &id) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("place_open")}, {QStringLiteral("id"), id}});
}
void CoreBridge::placeFolder(const QString &into) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("place_folder")}, {QStringLiteral("into"), into}});
}
void CoreBridge::importReadPath(const QString &path) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("import_read")}, {QStringLiteral("path"), path}});
}
void CoreBridge::placeExport(const QString &name, const QVariantList &routes, const QVariantList &tracks,
                             const QVariantList &markers, const QVariantList &dashboards) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("place_export")},
                            {QStringLiteral("name"), name},
                            {QStringLiteral("routes"), QJsonArray::fromVariantList(routes)},
                            {QStringLiteral("tracks"), QJsonArray::fromVariantList(tracks)},
                            {QStringLiteral("markers"), QJsonArray::fromVariantList(markers)},
                            {QStringLiteral("dashboards"), QJsonArray::fromVariantList(dashboards)}});
}
namespace {
// The files in `dir` and below, in bytes; but of the compiled chart sets ("chartset-N..."), only
// `chartset`'s: an older one waits for the next start to be deleted (it may still be open), and
// counting it made removing charts look like it took more space.
qint64 folderBytes(const QString &dir, const QString &chartset = {}) {
    qint64 total = 0;
    QDirIterator it(dir, QDir::Files | QDir::Hidden, QDirIterator::Subdirectories);
    while (it.hasNext()) {
        const QFileInfo f = it.nextFileInfo();
        const QString name = f.fileName();
        if (name.startsWith(QStringLiteral("chartset-")) && !chartset.isEmpty()
            && !name.startsWith(chartset + u'.') && !name.startsWith(chartset + u'-'))
            continue;
        total += f.size();
    }
    return total;
}
}  // namespace

QVariantMap CoreBridge::diskUse() const {
    // The saved folder is beside the settings file (ADR-0009).
    const QString saved = QFileInfo(m_settingsPath).absolutePath() + QStringLiteral("/saved");
    // The weather forecasts too, beside it (chartcore wind/store.rs).
    const QString weather = QFileInfo(m_settingsPath).absolutePath() + QStringLiteral("/weather");
    const QStorageInfo disk(m_chartsDir.isEmpty() ? saved : m_chartsDir);
    const QString chartset = m_charts.value(QStringLiteral("chartset")).toString();
    return {{QStringLiteral("charts"), double(m_chartsDir.isEmpty() ? 0 : folderBytes(m_chartsDir, chartset))},
            {QStringLiteral("saved"), double(folderBytes(saved))},
            {QStringLiteral("weather"), double(folderBytes(weather))},
            {QStringLiteral("free"), double(disk.isValid() ? disk.bytesAvailable() : -1)}};
}
void CoreBridge::markerAdd(double lat, double lon, const QString &icon, const QString &name) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("marker_add")}, {QStringLiteral("lat"), lat},
                            {QStringLiteral("lon"), lon}, {QStringLiteral("icon"), icon},
                            {QStringLiteral("name"), name}});
}
void CoreBridge::markerRename(int index, double at, const QString &name) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("marker_rename")},
                            {QStringLiteral("index"), index},
                            {QStringLiteral("at"), at},
                            {QStringLiteral("name"), name}});
}
void CoreBridge::markerShow(int index, double at, bool shown) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("marker_show")},
                            {QStringLiteral("index"), index},
                            {QStringLiteral("at"), at},
                            {QStringLiteral("shown"), shown}});
}
void CoreBridge::markerDelete(int index, double at) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("marker_delete")},
                            {QStringLiteral("index"), index},
                            {QStringLiteral("at"), at}});
}

void CoreBridge::saveReport(const QString &text) {
    sendCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("save_report")}, {QStringLiteral("text"), text}});
}

void CoreBridge::copyText(const QString &text) { QGuiApplication::clipboard()->setText(text); }

QString CoreBridge::licenceText(const QString &file) const {
    // Only a plain name in that folder: nothing else of the app's files is readable this way.
    if (file.contains(u'/') || file.contains(u'\\') ||file.contains(u':')) return {};
    QFile f(QStringLiteral(":/licences/") + file);
    if (!f.open(QIODevice::ReadOnly | QIODevice::Text)) return {};
    return QString::fromUtf8(f.readAll());
}

// Every command comes through one of these two, so every download is checked here.
void CoreBridge::sendCommand(const QJsonObject &command) {
    if (downloadsAsked() && heldBack(command)) return;
    deliver(QJsonDocument(command).toJson(QJsonDocument::Compact));
}

void CoreBridge::sendCommand(const QString &json) {
    const QByteArray utf8 = json.toUtf8();
    // Read back only when a download may be held back.
    if (downloadsAsked() && heldBack(QJsonDocument::fromJson(utf8).object())) return;
    deliver(utf8);
}

// On a metered connection that the setting doesn't allow downloads on.
bool CoreBridge::downloadsAsked() const {
    return m_network.value(QStringLiteral("metered")).toBool() && !m_network.value(QStringLiteral("may_download")).toBool();
}

bool CoreBridge::heldBack(const QJsonObject &command) {
    static const QStringList downloads = {QStringLiteral("charts_get"), QStringLiteral("charts_update_all"),
                                          QStringLiteral("charts_refresh"), QStringLiteral("weather_download")};
    if (!downloads.contains(command.value(QStringLiteral("cmd")).toString()) || command.value(QStringLiteral("once")).toBool())
        return false;
    if (m_meteredAsk.isEmpty()) {
        m_meteredAsk = command.toVariantMap();
        emit meteredAskChanged();
    } else if (QJsonObject::fromVariantMap(m_meteredAsk) != command && !m_meteredWaiting.contains(command)) {
        m_meteredWaiting.append(command);
    }
    return true;
}

void CoreBridge::deliver(const QByteArray &utf8) {
    try {
        m_core->command(toRust(utf8));
    } catch (const rust::Error &e) {
        // A Rust Err(...) arrives as this exception (see chartcore-ffi). Only the command's
        // name: its fields can hold a Wi-Fi password.
        const QString cmd = QJsonDocument::fromJson(utf8).object().value(QStringLiteral("cmd")).toString();
        qWarning("chartcore refused %s: %s", qUtf8Printable(cmd), e.what());
    }
}

void CoreBridge::poll() {
    const rust::String json = m_core->state_json();
    const QJsonObject state = QJsonDocument::fromJson(bytesFromRust(json)).object();
    const auto part = [&state](const char *key) { return state.value(QLatin1String(key)); };

    readBoat(state);

    // The route only when it changes: QML redraws the lines from it.
    if (changed(m_routeSeen, part("route"))) {
        m_route = m_routeSeen.toObject().toVariantMap();
        emit routeChanged();
    }
    if (changed(m_suggestedRouteSeen, part("suggested_route"))) {
        m_suggestedRoute = m_suggestedRouteSeen.toObject().toVariantMap();
        emit suggestedRouteChanged();
    }
    // The saved routes (ADR-0009), why saving or opening last failed, whether the route on the
    // chart has changes not saved, the name offered for it, a file being imported, the places,
    // and the dashboard's pictures (where they're kept, the last one kept).
    const QJsonObject saved{{QStringLiteral("routes"), part("saved_routes")},
                            {QStringLiteral("error"), part("saved_error")},
                            {QStringLiteral("unsaved"), part("route_unsaved")},
                            {QStringLiteral("name"), part("route_suggested_name")},
                            {QStringLiteral("import"), part("import")},
                            {QStringLiteral("places"), part("places")},
                            {QStringLiteral("pictures_dir"), part("pictures_dir")},
                            {QStringLiteral("picture_added"), part("picture_added")}};
    if (changed(m_savedSeen, saved)) {
        m_savedRoutes = part("saved_routes").toArray().toVariantList();
        m_savedError = part("saved_error").toString();
        m_routeUnsaved = part("route_unsaved").toBool();
        m_routeSuggestedName = part("route_suggested_name").toString();
        m_importFile = part("import").toObject().toVariantMap();
        m_places = part("places").toObject().toVariantMap();
        m_picturesDir = part("pictures_dir").toString();
        m_pictureAdded = part("picture_added").toObject().toVariantMap();
        emit savedChanged();
    }
    // The tracks (FR-NAV-005): the list, the recording and the drawing's version.
    const QJsonArray tracksParts{part("tracks"), part("track_recording"), part("tracks_version")};
    if (changed(m_tracksSeen, tracksParts)) {
        m_tracks = part("tracks").toArray().toVariantList();
        m_trackRecording = part("track_recording").toObject().toVariantMap();
        m_tracksVersion = part("tracks_version").toDouble();
        emit tracksChanged();
    }
    // What became of a Stop: once per Stop.
    const QJsonObject stopped = part("track_stopped").toObject();
    if (const qint64 seq = stopped.value(QStringLiteral("seq")).toInteger(); seq != m_trackStoppedSeq) {
        m_trackStoppedSeq = seq;
        m_trackStopped = stopped.toVariantMap();
        if (seq > 0) emit trackStoppedChanged();
    }
    // The graphs' samples (the core's graphs.rs).
    const double graphTick = part("graph_tick").toDouble();
    if (graphTick != m_graphTick) {
        m_graphTick = graphTick;
        emit graphTickChanged();
    }
    // The markers (FR-NAV-014).
    if (changed(m_markersSeen, part("markers"))) {
        m_markers = m_markersSeen.toArray().toVariantList();
        emit markersChanged();
    }
    // Wi-Fi (the page lists the networks from it), the time zone, the connections and the
    // boat's values.
    if (changed(m_wifiSeen, part("wifi"))) {
        m_wifi = m_wifiSeen.toObject().toVariantMap();
        emit wifiChanged();
    }
    if (changed(m_timeZoneSeen, part("time_zone"))) {
        m_timeZone = m_timeZoneSeen.toObject().toVariantMap();
        emit timeZoneChanged();
    }
    if (changed(m_connectionsSeen, part("connections"))) {
        m_connections = m_connectionsSeen.toArray().toVariantList();
        emit connectionsChanged();
    }
    if (changed(m_boatValuesSeen, part("boat_values"))) {
        m_boatValues = m_boatValuesSeen.toArray().toVariantList();
        emit boatValuesChanged();
    }
    // The list and the network together, when either changed.
    if (changed(m_connectionListSeen, QJsonArray{part("connection_list"), part("network")})) {
        m_connectionList = part("connection_list").toArray().toVariantList();
        m_network = part("network").toObject().toVariantMap();
        emit connectionListChanged();
    }
    const QJsonObject notice = part("notice").toObject();
    const int noticeSeq = notice.value(QStringLiteral("seq")).toInt();
    if (noticeSeq != m_noticeSeq) {
        m_noticeSeq = noticeSeq;
        m_notice = notice.value(QStringLiteral("text")).toString();
        emit noticeChanged();
    }

    // The chart manager's state changes rarely, except during a download.
    const QJsonObject charts = part("charts").toObject();
    if (changed(m_chartsSeen, charts)) {
        m_charts = charts.toVariantMap();
        emit chartsChanged();
    }
    if (changed(m_settingsSeen, part("settings")) || !m_pendingSettings.isEmpty()) readSettings();
    // Dangers ahead (a boat at rest, or nothing ahead: never changes).
    if (changed(m_aheadSeen, part("ahead"))) {
        m_ahead = m_aheadSeen.toObject().toVariantMap();
        emit aheadChanged();
    }

    // A tap's answer, the tide (about once a minute while it's shown) and the tidal current:
    // only when a new answer arrives.
    const QJsonObject explain = part("explain").toObject();
    const qint64 explainSeq = explain.value(QStringLiteral("seq")).toInteger();
    if (explainSeq != m_explainSeq) {
        m_explainSeq = explainSeq;
        m_explain = explain.toVariantMap();
        emit explainChanged();
    }
    const QJsonObject tide = part("tide").toObject();
    const qint64 tideSeq = tide.value(QStringLiteral("seq")).toInteger();
    if (tideSeq != m_tideSeq) {
        m_tideSeq = tideSeq;
        m_tide = tide.toVariantMap();
        emit tideChanged();
    }
    const QJsonObject current = part("current").toObject();
    const qint64 currentSeq = current.value(QStringLiteral("seq")).toInteger();
    if (currentSeq != m_currentSeq) {
        m_currentSeq = currentSeq;
        m_current = current.toVariantMap();
        emit currentChanged();
    }
    readViewAnswers(state);

    // The wind forecast (FR-ENV-003): what's kept and a download under way; the wind along the
    // route when a new answer arrives; the wind at a spot.
    if (changed(m_weatherSeen, part("weather"))) {
        m_weather = m_weatherSeen.toObject().toVariantMap();
        emit weatherChanged();
    }
    const qint64 alongSeq = part("wind_along").toObject().value(QStringLiteral("seq")).toInteger();
    if (alongSeq != m_windAlongSeq) {
        m_windAlongSeq = alongSeq;
        emit windAlongChanged();
    }
    if (changed(m_windSeen, part("wind"))) {
        m_wind = m_windSeen.toObject().toVariantMap();
        emit windChanged();
    }
    // The ghost boats: the timeline's and the course's.
    if (changed(m_ghostSeen, QJsonArray{part("ghost"), part("course_ghost")})) {
        m_ghost = part("ghost").toObject().toVariantMap();
        m_courseGhost = part("course_ghost").toObject().toVariantMap();
        emit ghostChanged();
    }
    if (changed(m_routePlanSeen, part("route_plan"))) {
        m_routePlan = m_routePlanSeen.toObject().toVariantMap();
        emit routePlanChanged();
    }

    const qint64 coverageVersion = charts.value(QStringLiteral("coverage_version")).toInteger();
    if (coverageVersion != m_coverageVersion) {
        m_coverageVersion = coverageVersion;
        const rust::String coverage = m_core->charts_coverage_json();
        m_chartsCoverage = fromRust(coverage);
        emit chartsCoverageChanged();
    }
    const qint64 veilVersion = charts.value(QStringLiteral("veil_version")).toInteger();
    if (veilVersion != m_veilVersion) {
        m_veilVersion = veilVersion;
        const rust::String veil = m_core->charts_veil_json();
        m_chartsVeil = fromRust(veil);
        emit chartsVeilChanged();
    }

    // Our boat and the other ships as the map draws them (the core's map_ships.rs): one
    // GeoJSON collection each, passed on only when the drawing would change, so the map stays
    // idle while nothing moves (NFR-PERF-004).
    if (changed(m_ownShipSeen, part("map_own_ship"))) {
        m_ownShip = QString::fromUtf8(QJsonDocument(m_ownShipSeen.toObject()).toJson(QJsonDocument::Compact));
        emit ownShipChanged();
    }
    // Other ships (FR-DAT-010): the list, for the cards, and the drawing.
    if (changed(m_shipListSeen, part("ships"))) {
        m_shipList = m_shipListSeen.toArray().toVariantList();
        emit shipListChanged();
    }
    if (changed(m_shipsSeen, part("map_ships"))) {
        m_ships = QString::fromUtf8(QJsonDocument(m_shipsSeen.toObject()).toJson(QJsonDocument::Compact));
        emit shipsChanged();
    }
    // The sun and moon (sky.rs): changes once a minute at most.
    if (changed(m_skySeen, part("sky"))) {
        m_sky = m_skySeen.toObject().toVariantMap();
        emit skyChanged();
    }
    readAlarms(state);
}

// Where the boat is and how it's moving, and the small maps beside it. One signal for all of
// them, `stateChanged`, sent only when something QML shows changed: the values' ages change at
// every read, so the comparison is of what's shown, not of the state as it came.
void CoreBridge::readBoat(const QJsonObject &state) {
    const QJsonObject vessel = state.value(QStringLiteral("vessel")).toObject();
    const QJsonObject position = vessel.value(QStringLiteral("position")).toObject();
    const QJsonObject orientation = vessel.value(QStringLiteral("orientation")).toObject();
    const auto shown = [](const QJsonObject &value) { return value.value(QStringLiteral("value")); };
    const auto part = [&state](const char *key) { return state.value(QLatin1String(key)); };
    const QJsonArray now{
        !position.isEmpty(),
        position.value(QStringLiteral("stale")),
        shown(position),
        vessel.value(QStringLiteral("weak_fix")),
        shown(vessel.value(QStringLiteral("sog_knots")).toObject()),
        vessel.value(QStringLiteral("moving")),
        shown(vessel.value(QStringLiteral("cog_true_deg")).toObject()),
        orientation,
        part("position_source"),
        part("no_position"),
        part("position_signal"),
        part("network_look"),
        part("find"),
        part("display"),
        part("system"),
        part("ais_heard"),
        part("alarm_test"),
        part("tap_from_boat"),
    };
    if (!changed(m_boatSeen, now)) return;

    const QJsonObject here = shown(position).toObject();
    m_hasPosition = !position.isEmpty();
    m_positionStale = position.value(QStringLiteral("stale")).toBool();
    m_weakFix = vessel.value(QStringLiteral("weak_fix")).toBool();
    m_lat = here.value(QStringLiteral("lat")).toDouble();
    m_lon = here.value(QStringLiteral("lon")).toDouble();
    const QJsonValue sog = shown(vessel.value(QStringLiteral("sog_knots")).toObject());
    m_hasSog = sog.isDouble();
    m_sog = sog.toDouble();
    m_moving = vessel.value(QStringLiteral("moving")).toBool();
    const QJsonValue cog = shown(vessel.value(QStringLiteral("cog_true_deg")).toObject());
    m_cog = cog.isDouble() ? cog.toDouble() : qQNaN();
    m_orientation = orientation.value(QStringLiteral("deg")).toDouble();
    m_orientationSource = orientation.value(QStringLiteral("source")).toString();
    m_orientationUncertain = orientation.value(QStringLiteral("uncertain")).toBool();
    m_positionSource = part("position_source").toString();
    m_noPosition = part("no_position").toString();
    m_positionSignal = part("position_signal").toObject().toVariantMap();
    m_find = part("find").toObject().toVariantMap();
    m_display = part("display").toObject().toVariantMap();
    m_system = part("system").toObject().toVariantMap();
    m_aisHeard = part("ais_heard").toBool();
    m_alarmTest = part("alarm_test").toObject().toVariantMap();
    m_tapFromBoat = part("tap_from_boat").toObject().toVariantMap();
    emit stateChanged();
}

// The settings as the core has them, with the changes it hasn't applied yet (setSetting) laid
// over them. A change is dropped once the core's value matches it, or after PendingSettingMs if
// the core never takes it (a value it refuses).
void CoreBridge::readSettings() {
    const QJsonObject settings = m_settingsSeen.toObject();
    QJsonObject values = settings.value(QStringLiteral("values")).toObject();
    const qint64 now = QDateTime::currentMSecsSinceEpoch();
    for (auto it = m_pendingSettings.begin(); it != m_pendingSettings.end();) {
        if (values.value(it.key()) == it->value || now > it->until) {
            it = m_pendingSettings.erase(it);
        } else {
            values.insert(it.key(), it->value);
            ++it;
        }
    }
    const QVariantMap shown = values.toVariantMap();
    const bool ready = settings.value(QStringLiteral("ready")).toBool();
    const QString error = settings.value(QStringLiteral("last_error")).toString();
    if (shown == m_settings && ready == m_settingsReady && error == m_settingsError) return;
    m_settings = shown;
    m_settingsReady = ready;
    m_settingsError = error;
    emit settingsChanged();
}

// Each chart's answers (docs/10 §10.12): its current arrows, wind barbs, the tide its soundings
// use and how much it enlarges its charts, and a Current tile's place, by view name. Only when one changed: the chart
// redraws from them.
void CoreBridge::readViewAnswers(const QJsonObject &state) {
    QJsonObject answers;
    const auto merge = [&answers](const QString &view, const QString &key, const QJsonValue &value) {
        QJsonObject a = answers.value(view).toObject();
        a.insert(key, value);
        answers.insert(view, a);
    };
    const QJsonObject arrows = state.value(QStringLiteral("current_arrows")).toObject();
    for (auto it = arrows.begin(); it != arrows.end(); ++it)
        merge(it.key(), QStringLiteral("currentArrowsSeq"), it.value().toObject().value(QStringLiteral("seq")));
    const QJsonObject barbs = state.value(QStringLiteral("weather_barbs")).toObject();
    for (auto it = barbs.begin(); it != barbs.end(); ++it) {
        merge(it.key(), QStringLiteral("windBarbsSeq"), it.value().toObject().value(QStringLiteral("seq")));
        merge(it.key(), QStringLiteral("windSpeeds"), it.value().toObject().value(QStringLiteral("speeds")));
    }
    const QJsonObject tides = state.value(QStringLiteral("chart_tide")).toObject();
    for (auto it = tides.begin(); it != tides.end(); ++it)
        merge(it.key(), QStringLiteral("chartTide"), it.value());
    const QJsonObject currents = state.value(QStringLiteral("current_views")).toObject();
    for (auto it = currents.begin(); it != currents.end(); ++it)
        merge(it.key(), QStringLiteral("current"), it.value());
    const QJsonObject enlarged = state.value(QStringLiteral("enlarged")).toObject();
    for (auto it = enlarged.begin(); it != enlarged.end(); ++it)
        merge(it.key(), QStringLiteral("enlarged"), it.value());
    if (changed(m_viewAnswersSeen, answers)) {
        m_viewAnswers = answers.toVariantMap();
        emit viewAnswersChanged();
    }
}

// Alarms: shown in QML, sounded here, on this screen unless its sound is off; a chime for a
// new danger ahead; the countdown timer.
void CoreBridge::readAlarms(const QJsonObject &state) {
    const QJsonObject alarm = state.value(QStringLiteral("alarm")).toObject();
    if (changed(m_alarmSeen, alarm)) {
        m_alarm = alarm.toVariantMap();
        emit alarmChanged();
    }
    const bool soundOn = m_settings.value(QStringLiteral("alarms.sound")).toBool();
    m_sound.setSounding(alarm.value(QStringLiteral("sounding")).toBool() && soundOn,
                        alarm.value(QStringLiteral("clock_only")).toBool());
    // A chime when the count goes up (ahead.rs). Not the first state seen, which may carry a
    // count from before this screen started.
    const int chimes = state.value(QStringLiteral("ahead")).toObject().value(QStringLiteral("chime")).toInt();
    if (m_aheadChimes >= 0 && chimes > m_aheadChimes && soundOn)
        m_sound.chime();
    m_aheadChimes = chimes;
    // Its seconds left change while it runs.
    if (changed(m_timerSeen, state.value(QStringLiteral("timer")))) {
        m_timerState = m_timerSeen.toObject().toVariantMap();
        emit timerChanged();
    }
}

void CoreBridge::keepScreenOn(const QString &reason) {
#ifdef Q_OS_WIN
    if (reason == m_screenReason) return;
    // A request's reason is fixed when it's made, so a new reason is a new request.
    if (m_screenRequest) {
        PowerClearRequest(m_screenRequest, PowerRequestDisplayRequired);
        CloseHandle(m_screenRequest);
        m_screenRequest = nullptr;
    }
    m_screenReason = reason;
    if (reason.isEmpty()) return;
    std::wstring text = reason.toStdWString();
    REASON_CONTEXT context{};
    context.Version = POWER_REQUEST_CONTEXT_VERSION;
    context.Flags = POWER_REQUEST_CONTEXT_SIMPLE_STRING;
    context.Reason.SimpleReasonString = text.data();
    HANDLE request = PowerCreateRequest(&context);
    if (request == INVALID_HANDLE_VALUE) {
        qWarning("keepScreenOn: PowerCreateRequest failed (%lu)", GetLastError());
        m_screenReason.clear();
        return;
    }
    PowerSetRequest(request, PowerRequestDisplayRequired);
    m_screenRequest = request;
#else
    Q_UNUSED(reason);
#endif
}
