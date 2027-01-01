//! The core's task: starts the watchers that run throughout (USB GPS, gpsd, the boat's Wi-Fi,
//! the connections, the tick), then carries out each command as it comes.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use settings::keys;
use tokio::sync::mpsc;

use crate::{
    Command, Platform, SharedState, TICK, advance, ahead, anchor, boat_wifi, chart_manager, clock,
    connection, current, display, enlarged, explain, find, hazards, links, lock, markers, metered,
    mob, pictures, places, route, saved, suggest, system, tide, timezone, tracks, transfer,
    usb_gps, user_settings, wifi, wind,
};

/// One step of a task that runs as long as the core: a panic in it (a bug, here or in a
/// library) is logged by the panic hook and the task goes on with its next step. Left to unwind,
/// it would end the task for good: the alarms' tick, say, while the screen looked as before.
/// `AssertUnwindSafe`: what a step changes is the shared state, whose lock carries on after a
/// panic (see `lock`).
pub(crate) fn survive(step: impl FnOnce()) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(step));
}

/// The core's main task: carry out commands until the shell drops the [`crate::Core`].
pub(crate) async fn run(
    mut commands: mpsc::UnboundedReceiver<Command>,
    shared: SharedState,
    platform: Platform,
) {
    let device = platform == Platform::Device;
    // Looking for a USB GPS and for gpsd starts at once and runs throughout (FR-GPS-009:
    // zero configuration).
    let stop_usb = Arc::new(AtomicBool::new(false));
    if device {
        usb_gps::spawn(Arc::clone(&shared), Arc::clone(&stop_usb));
    } else {
        // No Wi-Fi to look at: on none, which is trusted (ADR-0008 §3), so connections open.
        lock(&shared).on_wifi = Some(boat_wifi::OnWifi::default());
    }
    let gpsd = tokio::spawn(on_device(device, connection::gpsd(Arc::clone(&shared))));
    // The list of connections, opened only on the boat's Wi-Fi (ADR-0008).
    let on_wifi = tokio::spawn(on_device(device, boat_wifi::watch(Arc::clone(&shared))));
    let links = tokio::spawn(links::run(Arc::clone(&shared)));
    let mut manual: Option<tokio::task::JoinHandle<()>> = None;
    let mut display = if device {
        display::Display::spawn(Arc::clone(&shared))
    } else {
        display::Display::none()
    };
    let look_ahead = tokio::spawn(ahead::watch(Arc::clone(&shared)));
    let diagnostics = tokio::spawn(on_device(device, system::watch(Arc::clone(&shared))));
    let wifi = tokio::spawn(on_device(device, wifi::watch(Arc::clone(&shared))));
    let track_points = tokio::spawn(tracks::watch(Arc::clone(&shared)));
    let drives = tokio::spawn(on_device(device, places::watch(Arc::clone(&shared))));
    timezone::start(&shared);
    // What changes with time moves on here, not when the state is read.
    let ticks = {
        let shared = Arc::clone(&shared);
        tokio::spawn(async move {
            let mut every = clock::every(TICK);
            loop {
                every.tick().await;
                survive(|| advance(&mut lock(&shared), Instant::now()));
            }
        })
    };
    // The boat moves on: is it somewhere without charts now? (A cheap check of the
    // catalogue's outlines, every few seconds.)
    let offers = {
        let shared = Arc::clone(&shared);
        tokio::spawn(async move {
            let mut every = clock::every(std::time::Duration::from_secs(3));
            loop {
                every.tick().await;
                survive(|| chart_manager::check_offer(&mut lock(&shared)));
            }
        })
    };

    while let Some(command) = commands.recv().await {
        // A command that panics (a bug, here or in a library) is logged by the panic hook and
        // the core carries on with the next: left to unwind, it would end the core's
        // thread, and with it every connection, while the shell went on showing the last state.
        // `AssertUnwindSafe`: what a command changes is the shared state, whose lock carries on
        // after a panic (see `lock`), and the handles below.
        let handled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match command {
            Command::ConnectTcp { host, port } => {
                if let Some(old) = manual.take() {
                    old.abort();
                }
                let label = format!("{host}:{port}");
                // A test option given on purpose: first in priority, on any network.
                manual = Some(tokio::spawn(connection::tcp(
                    links::MANUAL.to_string(),
                    connection::Kind::Manual,
                    label,
                    host,
                    port,
                    Arc::clone(&shared),
                )));
            }
            Command::Disconnect => {
                if let Some(old) = manual.take() {
                    old.abort();
                }
                lock(&shared).connections.remove(links::MANUAL);
            }
            Command::NetworkLookStop => connection::stop_look(&shared),
            Command::BoatWifiTrust => links::trust_current_wifi(&shared),
            Command::ConnectionsFind => find::start(&shared),
            Command::ConnectionsFindStop => find::stop(&shared),
            Command::ConnectionAdd {
                host,
                port,
                name,
                kind,
            } => links::change(
                &shared,
                links::Change::Add {
                    host,
                    port,
                    name,
                    kind: links::AddKind::from_name(kind.as_deref()),
                },
            ),
            Command::ConnectionSet {
                id,
                on,
                host,
                port,
                name,
            } => links::change(
                &shared,
                links::Change::Set {
                    id,
                    on,
                    host,
                    port,
                    name,
                },
            ),
            Command::ConnectionMove { id, by } => {
                links::change(&shared, links::Change::Move { id, by })
            }
            Command::ConnectionRemove { id } => {
                links::change(&shared, links::Change::Remove { id })
            }
            Command::ConnectionAskAgain { id } => {
                lock(&shared).ask_again.insert(id);
            }
            Command::ConnectionTrustServer { id } => {
                lock(&shared).trust_server.insert(id);
            }
            Command::ChartsOpen { dir } => chart_manager::open(&shared, dir.into()),
            Command::ChartsAreaAround { lat, lon, size_nm } => {
                let size = size_nm.unwrap_or(charts::area::DEFAULT_SIZE_NM);
                if let Some(area) = valid_area(charts::Area::around(charts::Pos { lon, lat }, size))
                {
                    chart_manager::set_area(&shared, area);
                }
            }
            Command::ChartsSetArea {
                west,
                south,
                east,
                north,
            } => {
                if let Some(area) = valid_area(charts::Area {
                    west,
                    south,
                    east,
                    north,
                }) {
                    chart_manager::set_area(&shared, area);
                }
            }
            Command::ChartsRefresh { once } => chart_manager::refresh_catalogue(&shared, once),
            Command::ChartsGet { once } => chart_manager::get_area(&shared, once),
            Command::ChartsUpdateAll { once } => chart_manager::update_all(&shared, once),
            Command::ChartsRemove { name } => chart_manager::remove(&shared, name),
            Command::ChartsRemoveArea => chart_manager::remove_area(&shared),
            Command::ChartsRemoveTitled { title } => chart_manager::remove_titled(&shared, title),
            Command::ChartsCancel => chart_manager::cancel(&shared),
            Command::ChartsMapView { lat, lon, zoom } => {
                if [lat, lon, zoom].iter().all(|v| v.is_finite()) {
                    chart_manager::map_view(&shared, lat, lon, zoom);
                }
            }
            Command::ChartsEnlarged {
                view,
                lat,
                lon,
                zoom,
                west,
                south,
                east,
                north,
            } => enlarged::ask(&shared, &view, [lat, lon], [west, south, east, north], zoom),
            Command::ChartsEnlargedClear { view } => lock(&shared).enlarged.clear(&view),
            Command::ChartsOfferDismiss => chart_manager::dismiss_offer(&shared),
            Command::NetworkLook => {
                tokio::spawn(connection::look(Arc::clone(&shared), connection::LOOK_FOR));
            }
            Command::AheadAck => ahead::acknowledge(&shared),
            Command::AlarmsSilence => {
                let mut s = lock(&shared);
                s.alarms.silence();
                s.anchor.silence();
                s.mob.silence();
                s.timer.silence();
                s.test_alarm.stop();
                ahead::silence(&mut s);
            }
            Command::AlarmTest => lock(&shared).test_alarm.start(clock::real_unix()),
            Command::AlarmTestStop => lock(&shared).test_alarm.stop(),
            Command::TimerSet { seconds } => lock(&shared).timer.set(seconds),
            Command::ValueRangeReset { path } => lock(&shared).ranges.reset(&path),
            Command::TimerStart => lock(&shared).timer.start(clock::real_unix()),
            Command::TimerPause => lock(&shared).timer.pause(clock::real_unix()),
            Command::TimerReset => lock(&shared).timer.reset(),
            Command::MobMark => mob::press(&shared),
            Command::MobSilence => lock(&shared).mob.silence(),
            Command::MobCancel => mob::cancel(&shared),
            Command::MobUndo => mob::undo(&shared),
            Command::AnchorDrop { lat, lon } => {
                let at = match (lat, lon) {
                    (Some(lat), Some(lon)) => Some([lat, lon]),
                    _ => lock(&shared)
                        .vessel
                        .snapshot(Instant::now())
                        .fresh_position(),
                };
                if let Some([lat, lon]) = at.filter(|a| vessel::on_earth(a[0], a[1])) {
                    let a = anchor::Anchor {
                        lat,
                        lon,
                        since: clock::real_unix(),
                    };
                    user_settings::set(&shared, keys::ANCHOR_WATCH, a.to_setting());
                }
            }
            Command::AnchorMove { lat, lon } => {
                // Read and written under one lock.
                let mut s = lock(&shared);
                if let Some(a) = s.settings.nav.anchor.filter(|_| vessel::on_earth(lat, lon)) {
                    let moved = anchor::Anchor { lat, lon, ..a };
                    user_settings::set_in(&mut s, keys::ANCHOR_WATCH, moved.to_setting());
                }
            }
            Command::AnchorRaise => {
                user_settings::set(&shared, keys::ANCHOR_WATCH, serde_json::json!(""));
            }
            Command::SettingsOpen { path } => {
                user_settings::open(&shared, path.as_ref());
                mob::restore(&shared);
                // The saved things and the wind forecast live beside the settings file.
                saved::open(&shared);
                wind::open(&shared);
                display.follow_settings(&shared);
            }
            Command::SettingsSet { key, value } => {
                user_settings::set_from_shell(&shared, &key, value);
                display.follow_settings(&shared);
                if key == metered::ALLOW {
                    metered::changed(&shared);
                }
            }
            Command::ExplainAt {
                lat,
                lon,
                zoom,
                radius_m,
                station,
                station_m,
                from,
                to,
            } => {
                let ask = from.zip(to).map(|(from, to)| tide::Ask {
                    station,
                    station_m,
                    from,
                    to,
                });
                explain::explain_at(&shared, lat, lon, zoom, radius_m, ask)
            }
            Command::TideAt {
                lat,
                lon,
                station,
                station_m,
                from,
                to,
            } => tide::tide_at(
                &shared,
                lat,
                lon,
                tide::Ask {
                    station,
                    station_m,
                    from,
                    to,
                },
            ),
            Command::TideClear => tide::clear(&shared),
            Command::CurrentAt {
                lat,
                lon,
                reach_m,
                from,
                to,
            } => current::current_at(&shared, lat, lon, current::Ask { reach_m, from, to }),
            Command::CurrentClear => current::clear(&shared),
            Command::CurrentView {
                view,
                lat,
                lon,
                reach_m,
                from,
                to,
            } => {
                current::current_view(&shared, &view, lat, lon, current::Ask { reach_m, from, to })
            }
            Command::CurrentsMap {
                view,
                west,
                south,
                east,
                north,
            } => current::arrows(&shared, &view, west, south, east, north),
            Command::CurrentsMapClear { view } => current::arrows_clear(&shared, &view),
            Command::WeatherDownload {
                west,
                south,
                east,
                north,
                once,
            } => wind::download(&shared, west, south, east, north, once),
            Command::DeviceInternet { internet } => {
                lock(&shared).internet = Some(internet);
                metered::changed(&shared);
            }
            Command::WeatherCancel => wind::cancel(&shared),
            Command::WeatherMap {
                view,
                west,
                south,
                east,
                north,
                zoom,
            } => wind::barbs(&shared, &view, west, south, east, north, zoom),
            Command::WeatherMapClear { view } => wind::barbs_clear(&shared, &view),
            Command::WindAt { lat, lon, at } => wind::wind_at(&shared, lat, lon, at),
            Command::WindAlong { lat, lon } => wind::wind_along(&shared, lat, lon),
            Command::WindClear => wind::wind_clear(&shared),
            Command::ClockShift { seconds } => clock::shift(&mut lock(&shared), seconds),
            Command::TideChart {
                view,
                lat,
                lon,
                station,
                detail,
                before_h,
                after_h,
                zoom,
                west,
                south,
                east,
                north,
            } => tide::chart_at(
                &shared,
                &view,
                lat,
                lon,
                station,
                detail.then(|| tide::span(before_h, after_h)),
                zoom.zip(west.zip(south).zip(east.zip(north)))
                    .map(|(z, ((w, s), (e, n)))| (z, [w, s, e, n])),
            ),
            Command::TideChartClear { view } => tide::chart_clear(&shared, &view),
            Command::ViewClose { view } => {
                let mut s = lock(&shared);
                s.current_arrows.close(&view);
                s.enlarged.close(&view);
                s.chart_tide.close(&view);
                s.current_views.close(&view);
                s.weather.close(&view);
            }
            Command::Diagnostics { on } => lock(&shared).diagnostics = on,
            Command::RouteAdd { lat, lon } => route::edit(&shared, route::Edit::Add([lat, lon])),
            Command::RouteInsert { index, lat, lon } => {
                route::edit(&shared, route::Edit::Insert(index, [lat, lon]))
            }
            Command::RouteMove { index, lat, lon } => {
                route::edit(&shared, route::Edit::Move(index, [lat, lon]))
            }
            Command::RouteDelete { index } => route::edit(&shared, route::Edit::Delete(index)),
            Command::RouteClear => route::edit(&shared, route::Edit::Clear),
            Command::RouteLeave { unix } => route::set_leave(&shared, Some(unix)),
            Command::RouteFollow { on } => route::follow(&shared, on),
            Command::RouteSave {
                utc_offset_min,
                name,
            } => saved::save_route(&shared, clock::real_unix(), utc_offset_min, name.as_deref()),
            Command::RouteSuggestName { utc_offset_min } => {
                saved::suggest_route_name(&shared, clock::real_unix(), utc_offset_min)
            }
            Command::SuggestRouteOpen {
                from_boat,
                lat,
                lon,
            } => suggest::open(&shared, from_boat, [lat, lon]),
            Command::SuggestRoutePlan {
                safety_depth,
                mast_height,
                margin_m,
                avoid_lanes,
            } => suggest::plan(&shared, safety_depth, mast_height, margin_m, avoid_lanes),
            Command::SuggestRouteChange => suggest::change(&shared),
            Command::SuggestRouteClose => suggest::close(&shared),
            Command::DeviceNmea { line } => connection::device_nmea(&shared, &line),
            Command::DeviceWifi {
                ssids,
                no_local,
                own,
            } => {
                let mut s = lock(&shared);
                s.boat_own = own;
                s.on_wifi = Some(boat_wifi::OnWifi { ssids, no_local });
            }
            Command::RouteHazardAck { id } => hazards::ack(&shared, id),
            Command::RouteOpen { id } => saved::open_route(&shared, &id),
            Command::RouteSavedRename { id, name } => saved::rename_route(&shared, &id, &name),
            Command::RouteSavedDelete { id } => saved::delete_route(&shared, &id),
            Command::TrackStart => tracks::start(&shared, clock::real_unix()),
            Command::TrackStop { utc_offset_min } => tracks::stop(&shared, utc_offset_min),
            Command::TrackShow { id, on } => tracks::show(&shared, &id, on),
            Command::TrackRename { id, name } => tracks::rename(&shared, &id, &name),
            Command::TrackDelete { id } => tracks::delete(&shared, &id),
            Command::ImportRead { path } => transfer::read(&shared, std::path::Path::new(&path)),
            Command::ImportAdd {
                routes,
                tracks,
                markers,
                utc_offset_min,
            } => transfer::add(
                &shared,
                &routes,
                &tracks,
                &markers,
                clock::real_unix(),
                utc_offset_min,
            ),
            Command::ImportClose => transfer::close(&shared),
            Command::Export {
                path,
                routes,
                tracks,
                markers,
                dashboards,
            } => transfer::export(
                &shared,
                std::path::Path::new(&path),
                &routes,
                &tracks,
                &markers,
                &dashboards,
                clock::real_unix(),
            ),
            Command::PlacesWatch { on, home, folder } => {
                places::set_watching(&shared, on, home, folder)
            }
            Command::PlaceOpen { id } => places::open(&shared, id),
            Command::PictureAdd { path } => pictures::add(&shared, path),
            Command::PlaceFolder { into } => places::folder(&shared, &into),
            Command::PlaceExport {
                name,
                routes,
                tracks,
                markers,
                dashboards,
            } => places::export(
                &shared,
                &name,
                &routes,
                &tracks,
                &markers,
                &dashboards,
                clock::real_unix(),
            ),
            Command::MarkerAtBoat => markers::add_at_boat(&shared, clock::real_unix()),
            Command::MarkerAdd {
                lat,
                lon,
                icon,
                name,
            } => markers::add(&shared, lat, lon, &icon, &name, clock::real_unix()),
            Command::MarkerDelete { index, at } => markers::delete(&shared, index, at),
            Command::MarkerRename { index, at, name } => markers::rename(&shared, index, at, &name),
            Command::MarkerShow { index, at, shown } => markers::show(&shared, index, at, shown),
            Command::SaveReport { text } => system::save_report(&shared, text),
            Command::SettingsReset { key } => {
                user_settings::reset(&shared, &key);
                display.follow_settings(&shared);
            }
            Command::WifiWatch { on } => {
                lock(&shared).wifi.watching = on;
                if on {
                    wifi::page_opened(&shared);
                    wifi::scan_soon(&shared);
                }
            }
            Command::TimeZoneSet { zone } => timezone::set(&shared, zone),
            Command::WifiScan => wifi::scan_soon(&shared),
            Command::WifiConnect { ssid, password } => wifi::join(&shared, ssid, password),
            Command::WifiForget { ssid } => wifi::forget(&shared, ssid),
            Command::WifiEnable { on } => wifi::enable(&shared, on),
            #[cfg(test)]
            Command::TestPanic => panic!("a command with a bug"),
        }));
        if handled.is_err() {
            log::error!("a command failed; carrying on");
        }
    }
    stop_usb.store(true, Ordering::Relaxed);
    // Background jobs stop at their next check: a chart set being compiled or
    // downloaded, a forecast download.
    chart_manager::cancel(&shared);
    wind::cancel(&shared);
    ticks.abort();
    offers.abort();
    look_ahead.abort();
    diagnostics.abort();
    wifi.abort();
    track_points.abort();
    drives.abort();
    gpsd.abort();
    on_wifi.abort();
    // Aborting the list's task drops its connections' tasks' handles, not the tasks: the
    // runtime ending below stops them.
    links.abort();
    if let Some(task) = manual {
        task.abort();
    }
}

/// An area from a shell, checked: real numbers, on the globe, corners in order.
fn valid_area(a: charts::Area) -> Option<charts::Area> {
    let ok = [a.west, a.south, a.east, a.north]
        .iter()
        .all(|v| v.is_finite())
        && (-180.0..=180.0).contains(&a.west)
        && (-180.0..=180.0).contains(&a.east)
        && (-90.0..=90.0).contains(&a.south)
        && (-90.0..=90.0).contains(&a.north)
        && a.west < a.east
        && a.south < a.north;
    ok.then_some(a)
}

/// A watcher of the device, run only on one ([`Platform::Device`]). A future does nothing
/// until awaited, so one not run touches nothing.
async fn on_device(device: bool, watcher: impl std::future::Future<Output = ()>) {
    if device {
        watcher.await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(west: f64, south: f64, east: f64, north: f64) -> charts::Area {
        charts::Area {
            west,
            south,
            east,
            north,
        }
    }

    #[test]
    fn an_area_from_a_shell_is_checked() {
        assert!(valid_area(area(-123.0, 47.0, -122.0, 48.0)).is_some());
        assert!(valid_area(area(-180.0, -90.0, 180.0, 90.0)).is_some());
        for bad in [
            area(f64::NAN, 47.0, -122.0, 48.0),
            area(-123.0, 47.0, f64::INFINITY, 48.0),
            // Corners the wrong way round, or no area at all.
            area(-122.0, 47.0, -123.0, 48.0),
            area(-123.0, 48.0, -122.0, 47.0),
            area(-123.0, 47.0, -123.0, 48.0),
            // Off the globe.
            area(-181.0, 47.0, -122.0, 48.0),
            area(-123.0, 47.0, -122.0, 91.0),
        ] {
            assert_eq!(valid_area(bad), None, "{bad:?}");
        }
    }

    /// A box across the 180° meridian isn't supported yet (`charts::Area`, open question
    /// Q25): one around a boat at 179.9° E reaches past 180 and is refused.
    #[test]
    fn an_area_across_the_date_line_is_refused() {
        let around = charts::Area::around(
            charts::Pos {
                lon: 179.9,
                lat: 52.0,
            },
            25.0,
        );
        assert!(around.east > 180.0);
        assert_eq!(valid_area(around), None);
        assert_eq!(valid_area(area(179.0, 51.0, -179.0, 53.0)), None);
    }

    #[test]
    fn a_step_that_panics_doesnt_end_the_task() {
        let mut steps = 0;
        for i in 0..3 {
            survive(|| {
                steps += 1;
                assert!(i != 1, "a bug in one step");
            });
        }
        assert_eq!(steps, 3);
    }
}
