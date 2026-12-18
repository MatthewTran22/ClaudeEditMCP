//! Serves the page, its requests, the events and the media, to this computer only.
//!
//! The window and a normal browser both load the page from here, so there is one way to talk and one
//! thing to test. Three checks keep others out: it listens on 127.0.0.1 only, every visitor needs a
//! cookie that only the address with the key hands out, and requests from other web pages are refused.

use std::collections::HashMap;
use std::io::SeekFrom;
use std::net::SocketAddr;
use std::path::{Component, Path as FilePath, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use editor_core::{Frames, MediaId, Refused, Ticks, TimelineId, lay_out, refused};
use editor_messages::{Event, Reply, Request, TextPicture, address};
use futures_util::StreamExt;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::broadcast::error::RecvError;
use tokio_util::io::ReaderStream;

use crate::Engine;

/// One answer holds at most this much of a file. A browser allows six connections at a time, and a
/// player would otherwise keep one busy for as long as it lives.
const MOST_AT_ONCE: u64 = 4 * 1024 * 1024;

#[derive(Clone)]
struct Serving {
    engine: Arc<Engine>,
    web: PathBuf,
    key: String,
    port: u16,
}

/// Where the page can be found.
pub struct Server {
    pub port: u16,
    /// Open this once. It hands out the cookie and goes on to the plain address.
    pub address: String,
}

/// Start serving. `web` is the folder Trunk builds. Port 0 takes any free one.
pub async fn serve(
    engine: Arc<Engine>,
    web: PathBuf,
    port: u16,
    key: String,
) -> Result<Server, Refused> {
    let cannot =
        |e: std::io::Error| refused("cannot_serve", format!("Can't listen on port {port}: {e}"));
    let listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port)))
        .await
        .map_err(cannot)?;
    let port = listener.local_addr().map_err(cannot)?.port();
    let address = format!("http://127.0.0.1:{port}/?key={key}");
    let serving = Serving {
        engine,
        web,
        key,
        port,
    };
    let routes = Router::new()
        .route(address::API, post(api))
        .route(address::EVENTS, get(events))
        .route(
            address::UPLOAD,
            post(upload).layer(DefaultBodyLimit::disable()),
        )
        .route(address::TEXT, post(text))
        .route("/finished/{id}", get(finished))
        .route("/media/{id}/original", get(original))
        .route("/preview/{key}", get(preview))
        .route("/media/{id}/piece/{number}", get(piece))
        .route("/media/{id}/window/{number}", get(window))
        .route("/media/{id}/thumbs/{sheet}", get(thumbs))
        .route("/media/{id}/wave/{level}", get(wave))
        .route("/media/{id}/still", get(still))
        .route("/sound/{timeline}", get(sound))
        .fallback(page)
        .layer(from_fn_with_state(serving.clone(), guard))
        .with_state(serving);
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, routes).await {
            eprintln!("server stopped: {error}");
        }
    });
    Ok(Server { port, address })
}

// ---- Who may come in ----

async fn guard(State(s): State<Serving>, request: axum::extract::Request, next: Next) -> Response {
    let headers = request.headers();
    let text = |name: header::HeaderName| headers.get(name).and_then(|v| v.to_str().ok());
    let hosts = [
        format!("127.0.0.1:{}", s.port),
        format!("localhost:{}", s.port),
    ];
    let host_is_ours = text(header::HOST).is_some_and(|h| hosts.iter().any(|ours| ours == h));
    let from_our_page =
        text(header::ORIGIN).is_none_or(|o| hosts.iter().any(|ours| o == format!("http://{ours}")));
    if !host_is_ours || !from_our_page {
        return StatusCode::FORBIDDEN.into_response();
    }
    // Cookies are shared by all ports of 127.0.0.1, so the port is in the name.
    let cookie = format!("editor_{}={}", s.port, s.key);
    // The right key on any page of ours hands out the cookie and goes on to that page without the key.
    if request.uri().query() == Some(&format!("key={}", s.key)) {
        let set = format!("{cookie}; Path=/; HttpOnly; SameSite=Strict");
        let page = format!("/{}", request.uri().path().trim_start_matches('/'));
        return (
            [(header::SET_COOKIE, set), (header::LOCATION, page)],
            StatusCode::SEE_OTHER,
        )
            .into_response();
    }
    if !text(header::COOKIE).is_some_and(|all| all.split("; ").any(|c| c == cookie)) {
        return (
            StatusCode::FORBIDDEN,
            "Open the address with the key first.",
        )
            .into_response();
    }
    next.run(request).await
}

// ---- Talking ----

async fn api(
    State(s): State<Serving>,
    Json(request): Json<Request>,
) -> Json<Result<Reply, Refused>> {
    Json(away_from_async(move || s.engine.answer(request)).await)
}

/// Run something that may take a while, without holding up other requests.
async fn away_from_async<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Refused> + Send + 'static,
) -> Result<T, Refused> {
    tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| {
        Err(refused(
            "crashed",
            format!("Something went wrong inside the editor: {e}"),
        ))
    })
}

async fn events(State(s): State<Serving>, upgrade: WebSocketUpgrade) -> Response {
    let events = s.engine.events().subscribe();
    let engine = s.engine.clone();
    upgrade.on_upgrade(move |socket| async move {
        let listening = engine.page_listens();
        send_events(socket, events).await;
        drop(listening);
        // A page that closed mid-drag can never say it let go, so let go for it now
        // instead of making Claude wait for the drag to expire.
        let _ = away_from_async(move || engine.answer(Request::Dragging { now: false })).await;
    })
}

async fn send_events(mut socket: WebSocket, mut events: tokio::sync::broadcast::Receiver<Event>) {
    let mut first = true;
    loop {
        let event = if first {
            // Tells the page to load everything, now that no change can be missed any more.
            Event::Reopened
        } else {
            let Some(event) = next_event(&mut socket, &mut events).await else {
                return;
            };
            event
        };
        first = false;
        let Ok(text) = serde_json::to_string(&event) else {
            continue;
        };
        if socket.send(Message::Text(text.into())).await.is_err() {
            return;
        }
    }
}

/// None when the page is gone.
async fn next_event(
    socket: &mut WebSocket,
    events: &mut tokio::sync::broadcast::Receiver<Event>,
) -> Option<Event> {
    loop {
        tokio::select! {
            event = events.recv() => return match event {
                Ok(event) => Some(event),
                // The page fell behind and missed some: it must ask for everything again.
                Err(RecvError::Lagged(_)) => Some(Event::Reopened),
                Err(RecvError::Closed) => None,
            },
            // Pages send nothing here; this only notices that one closed.
            message = socket.recv() => match message {
                Some(Ok(_)) => {}
                _ => return None,
            },
        }
    }
}

/// Keeps the bytes as a file in the project, and answers with its path.
async fn upload(
    State(s): State<Serving>,
    Query(query): Query<HashMap<String, String>>,
    body: Body,
) -> Response {
    let name = query
        .get("name")
        .cloned()
        .unwrap_or_else(|| "file.bin".into());
    let (stem, ending) = name.rsplit_once('.').unwrap_or((&name, "bin"));
    let path = match s.engine.free_pasted_name(stem, ending, false) {
        Ok(path) => path,
        Err(problem) => return Json(Err::<String, _>(problem)).into_response(),
    };
    let saved = async {
        let mut file = tokio::fs::File::create(&path).await?;
        let mut parts = body.into_data_stream();
        while let Some(part) = parts.next().await {
            file.write_all(&part.map_err(std::io::Error::other)?)
                .await?;
        }
        file.flush().await
    };
    let problem = |e: std::io::Error| refused("cannot_write", format!("Can't save {name}: {e}"));
    Json(
        saved
            .await
            .map(|()| path.to_string_lossy().to_string())
            .map_err(problem),
    )
    .into_response()
}

async fn text(Json(what): Json<TextPicture>) -> Response {
    let drawn = away_from_async(move || {
        editor_playback::text::to_png(&editor_playback::text::draw(&what)?)
    })
    .await;
    bytes("image/png", drawn)
}

// ---- Media ----

async fn original(State(s): State<Serving>, Path(id): Path<u32>, headers: HeaderMap) -> Response {
    send_file(s.engine.open().media.original(MediaId(id)), &headers).await
}

async fn finished(State(s): State<Serving>, Path(id): Path<u32>, headers: HeaderMap) -> Response {
    send_file(s.engine.finished_file(id), &headers).await
}

async fn preview(
    State(s): State<Serving>,
    Path(key): Path<String>,
    headers: HeaderMap,
) -> Response {
    send_file(s.engine.open().media.preview_file(&key), &headers).await
}

async fn piece(
    State(s): State<Serving>,
    Path((id, number)): Path<(u32, u32)>,
    headers: HeaderMap,
) -> Response {
    send_file(s.engine.open().media.piece(MediaId(id), number), &headers).await
}

async fn window(
    State(s): State<Serving>,
    Path((id, number)): Path<(u32, u32)>,
    headers: HeaderMap,
) -> Response {
    // Made on the first ask, which takes about half a second: not on the thread that answers the page. When
    // the page goes on to another place it drops the request, and a window still waiting for its turn is
    // then not made at all: scrubbing across a long file must not leave a queue of windows nobody wants.
    let wanted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let _asked = Asked(wanted.clone());
    let made = away_from_async(move || {
        s.engine.open().media.window(MediaId(id), number, &wanted)
    })
    .await;
    match made {
        Ok(path) => send_file(Some(path), &headers).await,
        Err(problem) => (StatusCode::NOT_FOUND, Json(problem)).into_response(),
    }
}

/// Says "not wanted any more" when the request that made it is dropped.
struct Asked(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Drop for Asked {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

async fn thumbs(
    State(s): State<Serving>,
    Path((id, sheet)): Path<(u32, u32)>,
    headers: HeaderMap,
) -> Response {
    send_file(s.engine.open().media.thumbs(MediaId(id), sheet), &headers).await
}

async fn wave(State(s): State<Serving>, Path((id, level)): Path<(u32, u32)>) -> Response {
    let wave = s.engine.open().media.wave(MediaId(id), level);
    bytes("application/octet-stream", wave.ok_or_else(not_ready))
}

async fn still(
    State(s): State<Serving>,
    Path(id): Path<u32>,
    Query(query): Query<HashMap<String, i64>>,
) -> Response {
    let (at, width) = (
        query.get("at").copied().unwrap_or(0),
        query.get("width").copied().unwrap_or(320),
    );
    let picture = away_from_async(move || {
        s.engine
            .open()
            .media
            .still(MediaId(id), Ticks(at), width.clamp(16, 3840) as u32)
    })
    .await;
    bytes("image/jpeg", picture)
}

async fn sound(
    State(s): State<Serving>,
    Path(id): Path<u32>,
    Query(query): Query<HashMap<String, i64>>,
) -> Response {
    let ask = |name: &str| query.get(name).copied().unwrap_or(0);
    let (version, from, samples) = (
        ask("version"),
        Frames(ask("from")),
        ask("samples").clamp(0, 480_000) as usize,
    );
    let mixed = away_from_async(move || {
        let open = s.engine.open();
        let now = open.desk.now();
        if now.version != version as u64 {
            return Err(refused(
                "moved_on",
                "The project changed. Ask again with the new version.",
            ));
        }
        let t = now.project.timeline(TimelineId(id)).ok_or_else(not_ready)?;
        let sound = editor_playback::sound::mix(
            &now.project,
            &now.library,
            t,
            &lay_out(t),
            open.media.as_ref(),
            from,
            samples,
        );
        Ok(sound.iter().flat_map(|s| s.to_le_bytes()).collect())
    });
    bytes("application/octet-stream", mixed.await)
}

fn not_ready() -> Refused {
    refused("not_ready", "Not ready yet.")
}

fn bytes(kind: &str, bytes: Result<Vec<u8>, Refused>) -> Response {
    match bytes {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, kind),
                (header::CACHE_CONTROL, "no-store"),
            ],
            bytes,
        )
            .into_response(),
        Err(problem) => (StatusCode::NOT_FOUND, Json(problem)).into_response(),
    }
}

/// A file, or the part of it that was asked for.
async fn send_file(path: Option<PathBuf>, headers: &HeaderMap) -> Response {
    let Some(path) = path else {
        return (StatusCode::NOT_FOUND, Json(not_ready())).into_response();
    };
    match file_part(&path, headers).await {
        Ok(response) => response,
        Err(error) => (StatusCode::NOT_FOUND, error.to_string()).into_response(),
    }
}

async fn file_part(path: &FilePath, headers: &HeaderMap) -> std::io::Result<Response> {
    let mut file = tokio::fs::File::open(path).await?;
    let size = file.metadata().await?.len();
    let kind = (header::CONTENT_TYPE, content_type(path).to_string());
    let Some(range) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) else {
        let headers = [
            kind,
            (header::ACCEPT_RANGES, "bytes".into()),
            (header::CONTENT_LENGTH, size.to_string()),
        ];
        return Ok((headers, Body::from_stream(ReaderStream::new(file))).into_response());
    };
    let Some((start, end)) = read_range(range, size) else {
        return Ok((
            StatusCode::RANGE_NOT_SATISFIABLE,
            [(header::CONTENT_RANGE, format!("bytes */{size}"))],
        )
            .into_response());
    };
    file.seek(SeekFrom::Start(start)).await?;
    let length = end - start + 1;
    let headers = [
        kind,
        (header::ACCEPT_RANGES, "bytes".into()),
        (header::CONTENT_LENGTH, length.to_string()),
        (header::CONTENT_RANGE, format!("bytes {start}-{end}/{size}")),
    ];
    let body = Body::from_stream(ReaderStream::with_capacity(file.take(length), 256 * 1024));
    Ok((StatusCode::PARTIAL_CONTENT, headers, body).into_response())
}

/// "bytes=100-", "bytes=100-200" or "bytes=-500". First and last byte, both included.
fn read_range(text: &str, size: u64) -> Option<(u64, u64)> {
    let (start, end) = text.strip_prefix("bytes=")?.split_once('-')?;
    let last = size.checked_sub(1)?;
    let (start, end) = match (start.parse::<u64>().ok(), end.parse::<u64>().ok()) {
        (Some(start), end) => (start, end.unwrap_or(last)),
        (None, Some(from_end)) => (size.saturating_sub(from_end), last),
        (None, None) => return None,
    };
    let end = end.min(last).min(start.saturating_add(MOST_AT_ONCE - 1));
    (start <= end).then_some((start, end))
}

// ---- The page itself ----

async fn page(State(s): State<Serving>, uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');
    // A folder, such as "simple/", is its index page.
    let index = format!("{path}index.html");
    let asked = FilePath::new(if path.is_empty() || path.ends_with('/') {
        index.as_str()
    } else {
        path
    });
    if !asked
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    if !s.web.join("index.html").exists() {
        let hint = format!(
            "The page is not built yet. Run: trunk build   (looked in {})",
            s.web.display()
        );
        return (StatusCode::NOT_FOUND, hint).into_response();
    }
    // Say what to do instead of a bare "os error 3", for example when only the big page was built.
    if !s.web.join(asked).exists() {
        let hint = format!(
            "Not found: {}. If this is a page, build it with ./build-page.sh --dist {}",
            asked.display(),
            s.web.display()
        );
        return (StatusCode::NOT_FOUND, hint).into_response();
    }
    let mut response = send_file(Some(s.web.join(asked)), &headers).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-cache"),
    );
    response
}

fn content_type(path: &FilePath) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript",
        "wasm" => "application/wasm",
        "css" => "text/css",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        // Chrome refuses to try a .mkv or .mov with its own name, but plays what is inside.
        "mp4" | "mov" | "mkv" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ranges() {
        assert_eq!(read_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(read_range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(read_range("bytes=-30", 100), Some((70, 99)));
        assert_eq!(read_range("bytes=100-", 100), None);
        assert_eq!(
            read_range("bytes=0-", 100 * MOST_AT_ONCE),
            Some((0, MOST_AT_ONCE - 1))
        );
    }
}
