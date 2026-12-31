//! The page and what it asks for. Each request names its file; only what `/find` looks through is
//! remembered between them.
//!
//! - `/?open=`: the page, opening the files named (main.rs)
//! - `/places`: the folders the Open dialog has buttons for ([`files::Place`])
//! - `/downloads`: the maps to download and which are here ([`downloads::Listed`]); DELETE: deletes
//!   what was downloaded
//! - `POST /download?map=` or `?cell=`: downloads one, and answers with its path when done
//! - `/folder?path=`: a folder's subfolders and chart files (no path:
//!   where the Open dialog starts)
//! - `/info?file=`: a whole file ([`mbtiles::Info`])
//! - `/cell?file=&updates=`: an ENC cell, all of it ([`cell::Cell`]); `updates=false`: its base only
//! - `/set?folder=`: the outlines of all ENC cells in a folder ([`set::Set`])
//! - `/find?folder=&text=&classes=&values=`, or `file=` in place of the folder: a text in what the
//!   cells say ([`find::Found`]); `classes=73,74` and `values=75:4,75:3`: S-57 numbers that
//!   mean it
//! - `/sizes?file=&z=&x0=&x1=&y0=&y1=`: which tiles are in a block, and their sizes
//! - `/tile?file=&z=&x=&y=`: one tile's contents ([`mbtiles::Tile`]); 404 when there's none
//! - `/sample?name=world|chart|cell`: the path of one of the tour's files (sample.rs)
//! - `/picture?file=&z=&x=&y=`: a raster tile's image

use std::path::PathBuf;

use axum::extract::{Query, Request};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::{cell, downloads, files, find, mbtiles, sample, set};

pub fn router() -> Router {
    let text = |kind: &'static str, text: &'static str| {
        get(move || async move { ([(header::CONTENT_TYPE, kind)], text) })
    };
    let script = |code| text("text/javascript", code);
    Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../web/index.html")) }),
        )
        .route("/app.js", script(include_str!("../web/app.js")))
        .route("/s57.js", script(include_str!("../web/s57.js")))
        .route("/cell.js", script(include_str!("../web/cell.js")))
        .route("/set.js", script(include_str!("../web/set.js")))
        .route("/here.js", script(include_str!("../web/here.js")))
        .route("/find.js", script(include_str!("../web/find.js")))
        .route("/open.js", script(include_str!("../web/open.js")))
        .route("/learn.js", script(include_str!("../web/learn.js")))
        .route(
            "/icon.svg",
            text("image/svg+xml", include_str!("../web/icon.svg")),
        )
        .route("/places", get(places))
        .route("/folder", get(folder))
        .route("/downloads", get(downloaded).delete(delete_downloads))
        .route("/download", post(download))
        .route("/sample", get(sample_file))
        .route("/info", get(info))
        .route("/cell", get(enc_cell))
        .route("/set", get(cell_set))
        .route("/find", get(found))
        .route("/sizes", get(sizes))
        .route("/tile", get(tile))
        .route("/picture", get(picture))
        .layer(middleware::from_fn(only_this_computer))
}

#[derive(Deserialize)]
struct FolderQuery {
    path: Option<PathBuf>,
}

#[derive(Deserialize)]
struct FileQuery {
    file: PathBuf,
}

#[derive(Deserialize)]
struct BlockQuery {
    file: PathBuf,
    z: u8,
    x0: u32,
    x1: u32,
    y0: u32,
    y1: u32,
}

#[derive(Deserialize)]
struct TileQuery {
    file: PathBuf,
    z: u8,
    x: u32,
    y: u32,
}

async fn places() -> Response {
    answer(|| Ok::<_, std::io::Error>(Some(files::places()))).await
}

#[derive(Serialize)]
struct Downloads {
    folder: PathBuf,
    maps: Vec<downloads::Listed>,
}

async fn downloaded() -> Response {
    answer(|| {
        Ok::<_, std::io::Error>(Some(Downloads {
            folder: downloads::folder(),
            maps: downloads::list(),
        }))
    })
    .await
}

async fn delete_downloads() -> Response {
    answer(|| downloads::delete().map(Some)).await
}

#[derive(Deserialize)]
struct DownloadQuery {
    map: Option<String>,
    cell: Option<String>,
}

// A POST, which another site's page can't send here without its Origin, and so is refused.
async fn download(Query(q): Query<DownloadQuery>) -> Response {
    answer(move || match (q.map, q.cell) {
        (Some(map), _) => downloads::map(&map),
        (_, Some(cell)) => downloads::cell(&cell).map(Some),
        _ => Ok(None),
    })
    .await
}

async fn folder(Query(q): Query<FolderQuery>) -> Response {
    let path = q.path.unwrap_or_else(files::start);
    answer(move || files::folder(&path).map(Some)).await
}

#[derive(Deserialize)]
struct SampleQuery {
    name: sample::Sample,
}

async fn sample_file(Query(q): Query<SampleQuery>) -> Response {
    answer(move || sample::file(q.name).map(Some)).await
}

async fn info(Query(q): Query<FileQuery>) -> Response {
    answer(move || mbtiles::info(&q.file).map(Some)).await
}

#[derive(Deserialize)]
struct CellQuery {
    file: PathBuf,
    updates: bool,
}

async fn enc_cell(Query(q): Query<CellQuery>) -> Response {
    answer(move || cell::read(&q.file, q.updates).map(Some)).await
}

#[derive(Deserialize)]
struct SetQuery {
    folder: PathBuf,
}

async fn cell_set(Query(q): Query<SetQuery>) -> Response {
    answer(move || set::read(&q.folder).map(Some)).await
}

#[derive(Deserialize)]
struct FindQuery {
    folder: Option<PathBuf>,
    file: Option<PathBuf>,
    text: String,
    #[serde(default)]
    classes: String,
    #[serde(default)]
    values: String,
}

async fn found(Query(q): Query<FindQuery>) -> Response {
    let wanted = find::Wanted {
        text: q.text,
        classes: (q.classes.split(',').filter_map(|c| c.parse().ok())).collect(),
        values: (q.values.split(',').filter_map(|v| v.split_once(':')))
            .filter_map(|(attribute, number)| Some((attribute.parse().ok()?, number.to_owned())))
            .collect(),
    };
    answer(move || match (q.file, q.folder) {
        (Some(file), _) => Ok(Some(find::in_cell(&file, &wanted))),
        (_, Some(folder)) => find::in_folder(&folder, &wanted).map(Some),
        _ => Ok(None),
    })
    .await
}

async fn sizes(Query(q): Query<BlockQuery>) -> Response {
    answer(move || mbtiles::sizes(&q.file, q.z, (q.x0, q.x1), (q.y0, q.y1)).map(Some)).await
}

async fn tile(Query(q): Query<TileQuery>) -> Response {
    answer(move || mbtiles::tile(&q.file, q.z, q.x, q.y)).await
}

async fn picture(Query(q): Query<TileQuery>) -> Response {
    let read = off_thread(move || mbtiles::picture(&q.file, q.z, q.x, q.y)).await;
    match read {
        Ok(Some((kind, bytes))) => ([(header::CONTENT_TYPE, kind)], bytes).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(refused) => refused,
    }
}

/// The result as JSON: 404 for None, 400 with the reason for an error.
async fn answer<T, E>(read: impl FnOnce() -> Result<Option<T>, E> + Send + 'static) -> Response
where
    T: Serialize + Send + 'static,
    E: std::fmt::Display + Send + 'static,
{
    match off_thread(read).await {
        Ok(Some(found)) => Json(found).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(refused) => refused,
    }
}

/// Reading a file on a thread that may wait: adding up a large one takes seconds.
async fn off_thread<T, E>(
    read: impl FnOnce() -> Result<T, E> + Send + 'static,
) -> Result<T, Response>
where
    T: Send + 'static,
    E: std::fmt::Display + Send + 'static,
{
    match tokio::task::spawn_blocking(read).await {
        Ok(Ok(found)) => Ok(found),
        Ok(Err(e)) => Err((StatusCode::BAD_REQUEST, e.to_string()).into_response()),
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response()),
    }
}

/// The page reads any file the user can, with no login. Binding to localhost isn't enough: a name
/// that resolves to 127.0.0.1 (DNS rebinding) lets another site's page past the browser's
/// same-origin rules. So the Host must be this computer (as in chartsim, sim/src/web.rs).
async fn only_this_computer(request: Request, next: Next) -> Response {
    if from_this_computer(request.headers()) {
        next.run(request).await
    } else {
        (
            StatusCode::FORBIDDEN,
            "chartscope's page is for this computer only\n",
        )
            .into_response()
    }
}

fn from_this_computer(headers: &HeaderMap) -> bool {
    let text = |name| headers.get(name).and_then(|v| v.to_str().ok());
    let Some(host) = text(header::HOST) else {
        return false;
    };
    let name = host.split(':').next().unwrap_or("");
    matches!(name, "localhost" | "127.0.0.1")
        && text(header::ORIGIN).is_none_or(|o| o.strip_prefix("http://") == Some(host))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    use super::*;

    #[test]
    fn only_this_computer_and_its_own_page() {
        let with = |host: &str, origin: Option<&str>| {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, host.parse().unwrap());
            if let Some(o) = origin {
                h.insert(header::ORIGIN, o.parse().unwrap());
            }
            from_this_computer(&h)
        };
        assert!(with("localhost:8190", None));
        assert!(with("127.0.0.1:8190", Some("http://127.0.0.1:8190")));
        assert!(!with("localhost:8190", Some("https://example.com")));
        assert!(!with("rebound.example.com:8190", None));
        assert!(!from_this_computer(&HeaderMap::new()));
    }

    async fn get(addr: std::net::SocketAddr, path: &str) -> String {
        let mut s = TcpStream::connect(addr).await.unwrap();
        let req = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        s.write_all(req.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        tokio::time::timeout(Duration::from_secs(10), s.read_to_end(&mut out))
            .await
            .expect("no answer")
            .unwrap();
        String::from_utf8_lossy(&out).into_owned()
    }

    #[tokio::test]
    async fn the_page_and_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one.mbtiles");
        let tiles = [(enc::tile::TileId { z: 0, x: 0, y: 0 }, Vec::new())];
        enc::mbtiles::write(&path, &[("name", "One".into())], &tiles.into()).unwrap();
        let file = path.to_string_lossy().replace('\\', "/");
        let enc = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/enc/US5SEAGK/US5SEAGK.000"
        )
        .replace('\\', "/");

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = router();
        tokio::spawn(async move { axum::serve(listener, app).await });

        for (path, expected) in [
            ("/".to_string(), "text/html"),
            ("/app.js".to_string(), "text/javascript"),
            ("/learn.js".to_string(), "text/javascript"),
            ("/cell.js".to_string(), "text/javascript"),
            ("/s57.js".to_string(), "text/javascript"),
            ("/open.js".to_string(), "text/javascript"),
            ("/set.js".to_string(), "text/javascript"),
            ("/find.js".to_string(), "text/javascript"),
            (
                format!("/find?file={enc}&text=elliott&classes=73&values=75:4,75:3"),
                r#""name":"Elliott Bay""#,
            ),
            (
                format!("/set?folder={}", enc.trim_end_matches("/US5SEAGK.000")),
                r#""name":"US5SEAGK""#,
            ),
            ("/places".to_string(), "Test data"),
            ("/downloads".to_string(), "countries.mbtiles"),
            ("/icon.svg".to_string(), "image/svg+xml"),
            (format!("/cell?file={enc}&updates=true"), r#""update":1"#),
            (format!("/cell?file={enc}&updates=false"), r#""update":0"#),
            (
                format!("/folder?path={}", dir.path().display()).replace('\\', "/"),
                "one.mbtiles",
            ),
            (format!("/info?file={file}"), r#"["name","One"]"#),
            (
                format!("/sizes?file={file}&z=0&x0=0&x1=0&y0=0&y1=0"),
                r#""x":0"#,
            ),
            (
                format!("/tile?file={file}&z=0&x=0&y=0"),
                r#""format":"vector""#,
            ),
        ] {
            let r = get(addr, &path).await;
            assert!(
                r.starts_with("HTTP/1.1 200") && r.contains(expected),
                "{path}: {r}"
            );
        }
        for (path, status) in [
            (format!("/tile?file={file}&z=1&x=0&y=0"), "404"),
            (format!("/picture?file={file}&z=0&x=0&y=0"), "404"),
            // Only by POST.
            ("/download?map=countries.mbtiles".to_string(), "405"),
            (format!("/info?file={file}.missing"), "400"),
            (format!("/cell?file={file}&updates=true"), "400"),
        ] {
            let r = get(addr, &path).await;
            assert!(r.starts_with(&format!("HTTP/1.1 {status}")), "{path}: {r}");
        }
    }
}
