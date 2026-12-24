//! The MCP server of the desktop app: the official Rust SDK (`rmcp`), so an assistant can set up a scene, animate it and look at it.
//! Desktop only: the browser build does not contain it.
//!
//! Two ways in: `--mcp` over stdio (the assistant starts the studio and talks through the pipe: nothing to protect), and
//! `--mcp-http` over HTTP on `127.0.0.1` for an assistant that attaches to the studio that is already open. The HTTP form wants
//! `Authorization: Bearer <token>` on every request (see [`load_or_create_token`]), refuses any request that carries an `Origin`
//! header (a web page), and `rmcp` itself refuses a `Host` that is not a loopback name. What a tool may read or write is limited to
//! the folders of [`crate::mcp_access`].
//!
//! The server runs on its own thread. A tool call becomes an [`AppEvent::Mcp`] sent to the window's
//! event loop; the active mode answers it on the main thread (where the scene and the GPU are),
//! and the answer goes back through a channel. Nothing is shared between the threads.
//!
//! Stdout belongs to the protocol: the application logs on stderr.

use crate::applog::{write, Level, Log};
use crate::gpu::AppEvent;
use rmcp::handler::server::{router::tool::ToolRouter, wrapper::Parameters};
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{tool, tool_handler, tool_router, ErrorData, ServerHandler, ServiceExt};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use winit::event_loop::EventLoopProxy;

static ENABLED: AtomicBool = AtomicBool::new(false);

/// Turns the server on for this run (`--mcp`).
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

static HTTP_PORT: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);

/// Turns the HTTP form on for this run (`--mcp-http`), on this port; `None` leaves it off.
pub fn set_http_port(port: Option<u16>) {
    HTTP_PORT.store(port.unwrap_or(0), Ordering::Relaxed);
}

pub fn http_port() -> Option<u16> {
    Some(HTTP_PORT.load(Ordering::Relaxed)).filter(|p| *p != 0)
}

/// Reads the options of the command line (`--mcp`, `--mcp-http`, `--mcp-port N`, `--mcp-read DIR`, `--mcp-write DIR`; the folders can be
/// repeated) and the preferences, and sets the run up. Folders given on the command line come first (a relative path starts in the first).
pub fn configure_from(args: &[String]) {
    let values = |key: &str| -> Vec<std::path::PathBuf> { args.iter().enumerate().filter(|(_, a)| *a == key).filter_map(|(i, _)| args.get(i + 1)).map(std::path::PathBuf::from).collect() };
    let prefs = tessera_studio_ui::config::Settings::load();
    let (mut read, mut write) = (values("--mcp-read"), values("--mcp-write"));
    read.extend(prefs.mcp_read.iter().cloned());
    write.extend(prefs.mcp_write.iter().cloned());
    crate::mcp_access::configure(&read, &write);
    set_enabled(args.iter().any(|a| a == "--mcp"));
    if args.iter().any(|a| a == "--mcp-http" || a == "--mcp-port") {
        let port = args.iter().position(|a| a == "--mcp-port").and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).or(prefs.mcp_port).unwrap_or(DEFAULT_PORT);
        set_http_port(Some(port));
    }
}

/// Starts what this run asked for: the stdio form and / or the HTTP form (whose address and command go to the terminal).
pub fn start_all(proxy: &EventLoopProxy<AppEvent>) {
    if enabled() {
        start(proxy.clone());
    }
    let Some(port) = http_port() else { return };
    let token = match load_or_create_token() {
        Ok(t) => t,
        Err(e) => return write(Log::Mcp, Level::Error, &e.to_string()),
    };
    match start_http(proxy.clone(), HttpConfig { port, token: token.clone() }) {
        Ok(()) => {
            let a = crate::mcp_access::access();
            let list = |v: &[std::path::PathBuf]| v.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ");
            eprintln!("tessera mcp: http://127.0.0.1:{port}/mcp (token in the preferences folder, file `mcp-token`)");
            eprintln!("tessera mcp: read in [{}], write in [{}]", list(a.read_roots()), list(a.write_roots()));
            eprintln!("tessera mcp: {}", client_command(port, &token));
        }
        Err(e) => write(Log::Mcp, Level::Error, &e.to_string()),
    }
}

/// What the mode answers.
pub enum McpReply {
    Json(Value),
    /// A picture (PNG bytes) with a few facts about it.
    Png(Vec<u8>, Value),
}

/// A tool call on its way to the main thread.
pub struct McpCall {
    pub tool: String,
    pub args: Value,
    pub reply: mpsc::Sender<Result<McpReply, String>>,
}

impl std::fmt::Debug for McpCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "McpCall({})", self.tool)
    }
}

/// The event loop's proxy, handed to the server thread.
///
/// `AppEvent` is not `Send` (a window being made travels in it), so winit will not let the proxy
/// cross threads. This thread only ever sends [`AppEvent::Mcp`], whose contents are all `Send`; the
/// queue the proxy writes to is guarded by winit, and nothing else is moved across.
#[derive(Clone)]
struct SendProxy(EventLoopProxy<AppEvent>);

// SAFETY: see the type's documentation: only `Send` data is ever sent through it from the other thread.
unsafe impl Send for SendProxy {}
unsafe impl Sync for SendProxy {}

/// Starts the server on its own thread; it ends when the client closes the pipe.
pub fn start(proxy: EventLoopProxy<AppEvent>) {
    let proxy = SendProxy(proxy);
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
            Ok(rt) => rt,
            Err(e) => return write(Log::Mcp, Level::Error, &e.to_string()),
        };
        rt.block_on(async move {
            match Tessera::new(proxy).serve(rmcp::transport::stdio()).await {
                Ok(service) => {
                    eprintln!("tessera mcp: serving on stdio");
                    let _ = service.waiting().await;
                }
                Err(e) => write(Log::Mcp, Level::Error, &e.to_string()),
            }
        });
    });
}

/// The running HTTP form: its port and what stops it.
static HTTP: std::sync::Mutex<Option<(u16, tokio_util::sync::CancellationToken)>> = std::sync::Mutex::new(None);

/// The port the HTTP form listens on, when it runs.
pub fn http_running() -> Option<u16> {
    HTTP.lock().ok().and_then(|g| g.as_ref().map(|(p, _)| *p))
}

/// Stops the HTTP form (the sessions end, the port is freed).
pub fn stop_http() {
    if let Some((_, stop)) = HTTP.lock().ok().and_then(|mut g| g.take()) {
        stop.cancel();
    }
}

/// The HTTP form of the server.
pub struct HttpConfig {
    pub port: u16,
    pub token: String,
}

/// The default port of the HTTP form.
pub const DEFAULT_PORT: u16 = 7878;

/// The secret that the HTTP form asks for: 32 random bytes in hexadecimal, kept in `mcp-token` in the preferences folder (readable by
/// the user only) so that the assistant's configuration stays valid from one run to the next.
pub fn load_or_create_token() -> Result<String, String> {
    let dir = tessera_studio_ui::config::config_dir().ok_or("no folder for the preferences")?;
    let path = dir.join("mcp-token");
    if let Ok(t) = std::fs::read_to_string(&path) {
        let t = t.trim().to_string();
        if t.len() >= 32 {
            return Ok(t);
        }
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("no random numbers: {e}"))?;
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    std::fs::write(&path, &token).map_err(|e| format!("{}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(token)
}

/// The same bytes, compared without stopping at the first difference.
fn same_secret(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// Lets a request through only with the token, and never from a web page.
async fn guard(axum::extract::State(token): axum::extract::State<std::sync::Arc<String>>, req: axum::extract::Request, next: axum::middleware::Next) -> axum::response::Response {
    use axum::http::{header, StatusCode};
    use axum::response::IntoResponse;
    if req.headers().contains_key(header::ORIGIN) {
        write(Log::Mcp, Level::Warn, "request from a web page refused");
        return (StatusCode::FORBIDDEN, "browser requests are refused").into_response();
    }
    let given = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    if !given.is_some_and(|g| same_secret(g.as_bytes(), token.as_bytes())) {
        write(Log::Mcp, Level::Warn, "request without the right token refused");
        return (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, "Bearer")], "unauthorized").into_response();
    }
    next.run(req).await
}

/// The router of the HTTP form: `/mcp`, behind [`guard`]. Cancelling `stop` ends its sessions.
fn http_router(proxy: SendProxy, token: String, stop: tokio_util::sync::CancellationToken) -> axum::Router {
    use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
    use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
    let mut config = StreamableHttpServerConfig::default();
    config.cancellation_token = stop;
    let service = StreamableHttpService::new(move || Ok(Tessera::new(proxy.clone())), std::sync::Arc::new(LocalSessionManager::default()), config);
    axum::Router::new().nest_service("/mcp", service).layer(axum::middleware::from_fn_with_state(std::sync::Arc::new(token), guard))
}

/// Starts the HTTP form on `127.0.0.1:<port>` (own thread, as [`start`]); one at a time. An error when the port cannot be taken.
pub fn start_http(proxy: EventLoopProxy<AppEvent>, cfg: HttpConfig) -> Result<(), String> {
    stop_http();
    // a port that was just let go may take a moment to be free
    let mut bound = std::net::TcpListener::bind(("127.0.0.1", cfg.port));
    for _ in 0..10 {
        if bound.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        bound = std::net::TcpListener::bind(("127.0.0.1", cfg.port));
    }
    let listener = bound.map_err(|e| format!("127.0.0.1:{}: {e}", cfg.port))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let proxy = SendProxy(proxy);
    let stop = tokio_util::sync::CancellationToken::new();
    if let Ok(mut g) = HTTP.lock() {
        *g = Some((cfg.port, stop.clone()));
    }
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
            Ok(rt) => rt,
            Err(e) => return write(Log::Mcp, Level::Error, &e.to_string()),
        };
        rt.block_on(async move {
            let listener = match tokio::net::TcpListener::from_std(listener) {
                Ok(l) => l,
                Err(e) => return write(Log::Mcp, Level::Error, &e.to_string()),
            };
            let app = http_router(proxy, cfg.token, stop.clone());
            if let Err(e) = axum::serve(listener, app).with_graceful_shutdown(stop.cancelled_owned()).await {
                write(Log::Mcp, Level::Error, &e.to_string());
            }
        });
    });
    Ok(())
}

/// A new token (the old one stops working at once: a running server restarts with the new one).
pub fn new_token(proxy: &EventLoopProxy<AppEvent>) -> Result<(), String> {
    let dir = tessera_studio_ui::config::config_dir().ok_or("no folder for the preferences")?;
    let _ = std::fs::remove_file(dir.join("mcp-token"));
    let token = load_or_create_token()?;
    if let Some(port) = http_running() {
        start_http(proxy.clone(), HttpConfig { port, token })?;
    }
    Ok(())
}

/// What the MCP window shows: the server's state, the token and the folders.
pub fn info(error: Option<String>) -> tessera_studio_ui::mcp_ui::McpInfo {
    let prefs = tessera_studio_ui::config::Settings::load();
    let a = crate::mcp_access::access();
    tessera_studio_ui::mcp_ui::McpInfo {
        running: http_running().is_some(),
        port: http_running().or(prefs.mcp_port).unwrap_or(DEFAULT_PORT),
        token: load_or_create_token().unwrap_or_default(),
        read: a.read_roots().to_vec(),
        write: a.write_roots().to_vec(),
        autostart: prefs.mcp_autostart,
        error,
    }
}

/// Carries out what the MCP window asked for and returns what it should show now.
pub fn apply(action: tessera_studio_ui::mcp_ui::McpAction, proxy: &EventLoopProxy<AppEvent>) -> tessera_studio_ui::mcp_ui::McpInfo {
    use tessera_studio_ui::mcp_ui::McpAction;
    let mut error = None;
    let mut prefs = tessera_studio_ui::config::Settings::load();
    match action {
        McpAction::Start(port) => match load_or_create_token().and_then(|token| start_http(proxy.clone(), HttpConfig { port, token })) {
            Ok(()) => {
                prefs.mcp_port = Some(port);
                if let Err(e) = prefs.save() {
                    error = Some(e);
                }
            }
            Err(e) => {
                stop_http();
                error = Some(e);
            }
        },
        McpAction::Stop => stop_http(),
        McpAction::NewToken => error = new_token(proxy).err(),
        McpAction::SetFolders { read, write } => {
            crate::mcp_access::set(crate::mcp_access::Access::new(&read, &write));
            prefs.mcp_read = crate::mcp_access::access().read_roots().to_vec();
            prefs.mcp_write = crate::mcp_access::access().write_roots().to_vec();
            error = prefs.save().err();
        }
        McpAction::Autostart(on) => {
            prefs.mcp_autostart = on;
            error = prefs.save().err();
        }
    }
    info(error)
}

/// What to type in a terminal to give the assistant the HTTP form (Claude Code).
pub fn client_command(port: u16, token: &str) -> String {
    format!("claude mcp add --transport http tessera http://127.0.0.1:{port}/mcp --header \"Authorization: Bearer {token}\"")
}

#[derive(Clone)]
struct Tessera {
    proxy: SendProxy,
    tool_router: ToolRouter<Self>,
}

impl Tessera {
    fn new(proxy: SendProxy) -> Self {
        Tessera { proxy, tool_router: Self::tool_router() }
    }

    /// Sends a call to the window and waits for what the mode says.
    async fn call(&self, tool: &str, args: Value) -> Result<CallToolResult, ErrorData> {
        let started = std::time::Instant::now();
        let (tx, rx) = mpsc::channel();
        self.proxy.0.send_event(AppEvent::Mcp(McpCall { tool: tool.to_string(), args, reply: tx })).map_err(|_| ErrorData::internal_error("the application is closing", None))?;
        let answer = tokio::task::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(120))).await.map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        // what was asked and how it went, never the arguments nor the answer
        let ms = started.elapsed().as_millis();
        match &answer {
            Ok(Ok(_)) => write(Log::Mcp, Level::Info, &format!("{tool}: ok ({ms} ms)")),
            Ok(Err(message)) => write(Log::Mcp, Level::Warn, &format!("{tool}: refused: {message}")),
            Err(_) => write(Log::Mcp, Level::Error, &format!("{tool}: no answer from the application")),
        }
        Ok(match answer {
            Ok(Ok(McpReply::Json(v))) => CallToolResult::success(vec![ContentBlock::text(serde_json::to_string_pretty(&v).unwrap_or_default())]),
            Ok(Ok(McpReply::Png(png, info))) => {
                use base64::Engine;
                CallToolResult::success(vec![ContentBlock::image(base64::engine::general_purpose::STANDARD.encode(png), "image/png"), ContentBlock::text(info.to_string())])
            }
            Ok(Err(message)) => CallToolResult::error(vec![ContentBlock::text(message)]),
            Err(_) => CallToolResult::error(vec![ContentBlock::text("the application did not answer in time (is a window open in the Viewer or Edit mode?)")]),
        })
    }
}

fn to_value<T: Serialize>(t: &T) -> Value {
    serde_json::to_value(t).unwrap_or(Value::Null)
}

// ---------------------------------------------------------------- the parameters of the tools

#[derive(Serialize, Deserialize, JsonSchema)]
struct Empty {}

#[derive(Serialize, Deserialize, JsonSchema)]
struct ListParams {
    /// An object (`model`, `view`, `stage`, `sky`, `ground`, `platform`, `lights/<id>`, `cameras/<id>`, `solids/<id>`, `walls/<id>`); every object when absent.
    object: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct Paths {
    /// Parameter paths, like `cameras/cam1/fov` or `model/rotation/1`.
    paths: Vec<String>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct PathValue {
    path: String,
    value: f64,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct SetParams {
    /// Parameters to set now (not keys: use set_key to animate).
    values: Vec<PathValue>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct CameraSpec {
    /// Name of the camera (for an update: its id or its name).
    name: String,
    /// Where the camera looks, in model radii from the model's centre (x right, y up, z toward the viewer). Default: the model's centre.
    target: Option<[f64; 3]>,
    /// Turn around the target, in degrees (0 = in front, 90 = from the right).
    yaw_deg: Option<f64>,
    /// Elevation above the horizon, in degrees.
    pitch_deg: Option<f64>,
    /// Distance from the target, in model radii (about 2.5 frames the whole model).
    distance: Option<f64>,
    /// Vertical field of view in degrees (a long lens is small: 20 to 35).
    fov: Option<f64>,
    /// Depth of field on (true) or infinite depth, everything sharp (false).
    dof: Option<bool>,
    /// The distance in focus, as a fraction of the distance to the target (1 = the target is sharp).
    focus: Option<f64>,
    /// How blurred what is out of focus is (4 to 40, default 18).
    aperture: Option<f64>,
    /// Read-only: the mouse cannot move it.
    locked: Option<bool>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct CameraRef {
    /// Id or name of a shooting camera; absent or null: the free view.
    camera: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct SetKey {
    /// Parameter path, like `cameras/cam1/orbit/yaw` (degrees), `cameras/cam1/orbit/pitch` (degrees), `cameras/cam1/orbit/distance` (model radii), `cameras/cam1/target/0..2` (model radii from the model's centre), `cameras/cam1/fov` (degrees), `model/position/0`, `lights/<id>/intensity`.
    path: String,
    /// Seconds.
    time: f64,
    value: f64,
    /// `smooth` (default), `linear`, `step` (held), `in`, `out`, `in_out`, `sine`, `cubic_in`, `cubic_out`, `expo`, `back`, `elastic`, `bounce`.
    easing: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct PathTime {
    path: String,
    time: f64,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct SetFormula {
    path: String,
    /// An expression of `t` and of other parameters: `35 + wiggle(0.5, 4)`, `get("model/position/0") * 2`; empty removes it.
    expression: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct Cut {
    /// Seconds.
    time: f64,
    /// Camera or composition (id or name) that takes over at that time.
    camera: String,
    /// How the picture before gives way: `cut` (default), `fade`, `wipe`, `iris`, `push`, `bands`, `clock` or `image`.
    transition: Option<String>,
    /// Seconds the transition lasts (default 1).
    transition_duration: Option<f64>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct TimelineSettings {
    duration: Option<f64>,
    fps: Option<f64>,
    /// The part that plays and loops: [start, end] in seconds; empty array clears it.
    work_zone: Option<Vec<f64>>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct SetTime {
    seconds: f64,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct Preset {
    /// desert, studio, showroom, plateau or baseplate.
    name: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct Capture {
    /// The time to show, in seconds; the current one when absent.
    time: Option<f64>,
    /// A shooting camera (id or name); the current view when absent.
    camera: Option<String>,
    /// Notice mode: the page to draw (from 1); the page on screen when absent.
    page: Option<u32>,
    /// Pixels (default 1280 x 720).
    width: Option<u32>,
    height: Option<u32>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct ContactSheet {
    /// The times to show, in seconds; evenly spread over the timeline when absent.
    times: Option<Vec<f64>>,
    /// How many frames when `times` is absent (default 8).
    count: Option<u32>,
    camera: Option<String>,
    /// Width of one frame in pixels (default 480).
    frame_width: Option<u32>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct Sequence {
    /// A folder (relative to where the application runs, or absolute; no `..`): `frame_0001.png`, `frame_0002.png`... are written there.
    directory: String,
    /// Pixels (default 1280 x 720).
    width: Option<u32>,
    height: Option<u32>,
    /// Keep one frame in n (default 1: every frame of the timeline at its frame rate).
    every: Option<u32>,
    /// A shooting camera; absent: the one the cuts choose, else the view.
    camera: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct FileArg {
    /// A path inside the folders the server may use (read: `--mcp-read`, the folder of the open model and the write folders; write: `--mcp-write`, `.json` only). Relative paths start in the first of those folders. No `..`.
    path: String,
    /// `save_scene` only: replace the file if it exists (refused by default).
    #[serde(default)]
    overwrite: bool,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct Lines {
    /// Line ids (from edit_list).
    ids: Option<Vec<u64>>,
    /// Part file, like `3001` or `3001.dat`.
    part: Option<String>,
    /// LDraw colour code.
    color: Option<i32>,
    /// Build step (1-based).
    step: Option<u32>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct ListLines {
    #[serde(flatten)]
    filter: Lines,
    offset: Option<u32>,
    /// Default 100, at most 1000.
    limit: Option<u32>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct SelectLines {
    #[serde(flatten)]
    filter: Lines,
    /// Every line of the file. With no filter and no `all`, the selection is cleared.
    all: Option<bool>,
    /// Add to the selection instead of replacing it.
    add: Option<bool>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct Move {
    /// [x, y, z] in LDU; y points down (negative goes up).
    delta: [f64; 3],
    /// Then let the selection rest on what is under it (default false: exact move).
    settle: Option<bool>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct Turn {
    /// `y` (vertical, default), `x` or `z`, as seen on screen.
    axis: Option<String>,
    /// Quarter turns, counter-clockwise seen from the positive end of the axis (default 1).
    quarters: Option<i32>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct Place {
    id: u64,
    /// [x, y, z] in LDU, y down; unchanged when absent.
    position: Option<[f64; 3]>,
    /// The nine numbers of the LDraw line (rows); unchanged when absent.
    rotation: Option<[f64; 9]>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct AddPart {
    part: String,
    color: Option<i32>,
    /// Exact origin [x, y, z] (LDU, y down). Absent: the part is dropped at `x`, `z` onto what is there.
    position: Option<[f64; 3]>,
    /// With `position`: the nine numbers of the rotation (rows).
    rotation: Option<[f64; 9]>,
    x: Option<f64>,
    z: Option<f64>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct Paint {
    /// LDraw colour code.
    color: i32,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct Action {
    action: String,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct StepChange {
    /// Move the selection by this many steps (-1: the one before).
    r#move: Option<i32>,
    /// Or end the step right after the selection.
    end_here: Option<bool>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct Visible {
    /// `hide`, `hide_others` or `show_all`.
    action: String,
    /// In a local edit, draw the rest faintly (true) or not at all.
    ghost: Option<bool>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct OpenFile {
    /// A file of the MPD (see app_state), or `index` (0 = main model).
    name: Option<String>,
    index: Option<u32>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct History {
    /// `undo` or `redo`.
    action: String,
    count: Option<u32>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct EditOptions {
    /// Refuse mouse moves that put a part into another.
    avoid_overlaps: Option<bool>,
    /// Moved and turned parts fall onto what is under them.
    rest_on_support: Option<bool>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct FindParts {
    /// Words of the name or description, like `brick 2 x 4`.
    query: String,
    limit: Option<u32>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct EditView {
    yaw_deg: Option<f64>,
    pitch_deg: Option<f64>,
    /// Frame `selection` or `all`.
    frame: Option<String>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoticePageAdd {
    /// The name of the page (what the table of contents and the PDF outline say).
    name: Option<String>,
    /// `start`, `after_cover` (default), `after_contents`, `before_parts`, `end`, `before_chapter`, `after_opener` or `after_step`.
    place: Option<String>,
    /// The step the last three places are about.
    step: Option<u32>,
    /// Listed in the table of contents and the outline (default true).
    in_contents: Option<bool>,
    /// The blocks to start with, as in `notice_block_set`.
    blocks: Option<Vec<Value>>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoticePageRef {
    /// The `id` of a custom page (see `app_state`).
    page_id: u32,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoticeBlockSet {
    /// The `id` of the custom page.
    page_id: u32,
    /// A block as the notice file writes it; without an `id` it is added, with the id of an existing block it replaces it. Blocks are bottom to top.
    /// `rect`: [left, top, width, height] as fractions of the page. `kind`: `{"Image": {"Shot": "cam3"}}` (a camera or composition id), `{"Image": {"Step": {"step": 12, "orientation": null}}}`
    /// or `{"Text": {"text": {"fr": "[b]Titre[/b]\nligne"}, "size": 0.03, "ink": 1710623, "fill": 16756480, "align": 1}}` (`fill` null: no shape; colours are numbers 0xRRGGBB; align 0 left, 1 centre, 2 right;
    /// marks `[b] [i] [u] [c=RRGGBB] [s=1.5]`). `shape`: `{"Rect": {"radius": 0.06}}`, `"Ellipse"` or `{"Polygon": [[x, y], ...]}`. `arrow`: `{"to": [x, y], "dashed": false, "bend": 0.3}` (from the block to a place of the page).
    /// `look`: `{"style": "Color"|"Clay"|"Wireframe", "edges": true, "decor": true}`. `outline`: `{"color": 1710623, "width": 6.0}`.
    block: Value,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoticeBlockRef {
    page_id: u32,
    block_id: u32,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoticePage {
    /// Page number, from 1.
    page: u32,
}

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoticeSave {
    /// A `.tsra` file to update with the model and its notice (the staging, cameras and animation it holds stay); absent: only the notice kept beside the model is written.
    path: Option<String>,
    /// Replace the file if it exists (refused by default).
    #[serde(default)]
    overwrite: bool,
}

#[tool_router]
impl Tessera {
    #[tool(description = "In Edit mode: the file being edited, its sub-models, selection and options. Otherwise the state of the application: mode, model (name, centre and radius in world units), time and timeline, shooting cameras (with their orbit), cuts, the staging and the objects whose parameters can be read and animated.")]
    async fn app_state(&self, _p: Parameters<Empty>) -> Result<CallToolResult, ErrorData> {
        self.call("app_state", Value::Null).await
    }

    #[tool(description = "The parameters of an object (or of every object) with their current values. These paths are what get_params, set_params, set_key and set_formula take.")]
    async fn list_params(&self, p: Parameters<ListParams>) -> Result<CallToolResult, ErrorData> {
        self.call("list_params", to_value(&p.0)).await
    }

    #[tool(description = "The current value of parameters.")]
    async fn get_params(&self, p: Parameters<Paths>) -> Result<CallToolResult, ErrorData> {
        self.call("get_params", to_value(&p.0)).await
    }

    #[tool(description = "Sets parameters to a value now (the model's placement, a light's intensity, the exposure...). To animate, use set_key.")]
    async fn set_params(&self, p: Parameters<SetParams>) -> Result<CallToolResult, ErrorData> {
        self.call("set_params", to_value(&p.0)).await
    }

    #[tool(description = "Chooses the staging: desert, studio, showroom, plateau or baseplate (sky, ground, lights).")]
    async fn stage_preset(&self, p: Parameters<Preset>) -> Result<CallToolResult, ErrorData> {
        self.call("stage_preset", to_value(&p.0)).await
    }

    #[tool(description = "Adds a shooting camera placed by an orbit around a target (distances in model radii). Returns its id.")]
    async fn add_camera(&self, p: Parameters<CameraSpec>) -> Result<CallToolResult, ErrorData> {
        self.call("add_camera", to_value(&p.0)).await
    }

    #[tool(description = "Changes a shooting camera (found by id or name): only the fields given change.")]
    async fn update_camera(&self, p: Parameters<CameraSpec>) -> Result<CallToolResult, ErrorData> {
        self.call("update_camera", to_value(&p.0)).await
    }

    #[tool(description = "Removes a shooting camera (id or name).")]
    async fn remove_camera(&self, p: Parameters<CameraRef>) -> Result<CallToolResult, ErrorData> {
        self.call("remove_camera", to_value(&p.0)).await
    }

    #[tool(description = "Looks through a shooting camera, or back to the free view when none is given.")]
    async fn look_through(&self, p: Parameters<CameraRef>) -> Result<CallToolResult, ErrorData> {
        self.call("look_through", to_value(&p.0)).await
    }

    #[tool(description = "Sets a keyframe: the parameter has this value at this time (it eases between keys). Cameras animate best through `cameras/<id>/orbit/yaw|pitch|distance` (degrees, degrees, model radii), `cameras/<id>/target/0..2` (model radii from the centre), `cameras/<id>/fov` (degrees), and `cameras/<id>/dof/focus|aperture` when the camera has a depth of field.")]
    async fn set_key(&self, p: Parameters<SetKey>) -> Result<CallToolResult, ErrorData> {
        self.call("set_key", to_value(&p.0)).await
    }

    #[tool(description = "Removes the keyframe of a parameter at a time.")]
    async fn remove_key(&self, p: Parameters<PathTime>) -> Result<CallToolResult, ErrorData> {
        self.call("remove_key", to_value(&p.0)).await
    }

    #[tool(description = "Drives a parameter with an expression of the time and of other parameters (empty removes it).")]
    async fn set_formula(&self, p: Parameters<SetFormula>) -> Result<CallToolResult, ErrorData> {
        self.call("set_formula", to_value(&p.0)).await
    }

    #[tool(description = "A cut: from this time the picture comes from this camera or composition (see app_state), with an optional transition.")]
    async fn add_cut(&self, p: Parameters<Cut>) -> Result<CallToolResult, ErrorData> {
        self.call("add_cut", to_value(&p.0)).await
    }

    #[tool(description = "Removes every key, cut and formula of the timeline.")]
    async fn clear_timeline(&self, _p: Parameters<Empty>) -> Result<CallToolResult, ErrorData> {
        self.call("clear_timeline", Value::Null).await
    }

    #[tool(description = "Duration, frame rate and work zone of the timeline.")]
    async fn set_timeline(&self, p: Parameters<TimelineSettings>) -> Result<CallToolResult, ErrorData> {
        self.call("set_timeline", to_value(&p.0)).await
    }

    #[tool(description = "Moves the playhead.")]
    async fn set_time(&self, p: Parameters<SetTime>) -> Result<CallToolResult, ErrorData> {
        self.call("set_time", to_value(&p.0)).await
    }

    #[tool(description = "A picture of the scene (the 3D view, no interface) at a time, through a camera; in Edit mode, the editor's view with its selection (only width and height apply). Returns a PNG.")]
    async fn capture(&self, p: Parameters<Capture>) -> Result<CallToolResult, ErrorData> {
        self.call("capture", to_value(&p.0)).await
    }

    #[tool(description = "One PNG with several frames of the animation side by side, to judge it at a glance.")]
    async fn contact_sheet(&self, p: Parameters<ContactSheet>) -> Result<CallToolResult, ErrorData> {
        self.call("contact_sheet", to_value(&p.0)).await
    }

    #[tool(description = "Renders the animation as numbered PNG images in a folder (at the timeline's frame rate, through the cuts). Returns how many were written.")]
    async fn render_sequence(&self, p: Parameters<Sequence>) -> Result<CallToolResult, ErrorData> {
        self.call("render_sequence", to_value(&p.0)).await
    }

    #[tool(description = "Saves the whole scene (staging, cameras, timeline) as a JSON file.")]
    async fn save_scene(&self, p: Parameters<FileArg>) -> Result<CallToolResult, ErrorData> {
        self.call("save_scene", to_value(&p.0)).await
    }

    #[tool(description = "Loads a scene saved by save_scene (or by the Scene > Save menu).")]
    async fn load_scene(&self, p: Parameters<FileArg>) -> Result<CallToolResult, ErrorData> {
        self.call("load_scene", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). The lines (parts and sub-models) of the file being edited, filtered and paged: id, part, colour, position, rotation, step, box, selection and visibility. LDU, y points down.")]
    async fn edit_list(&self, p: Parameters<ListLines>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_list", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). Selects lines by id, part, colour or step; most edit tools act on the selection.")]
    async fn edit_select(&self, p: Parameters<SelectLines>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_select", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). Moves the selection by an exact amount. Overlaps are reported, not refused.")]
    async fn edit_move(&self, p: Parameters<Move>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_move", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). Turns the selection by quarter turns, as one block.")]
    async fn edit_rotate(&self, p: Parameters<Turn>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_rotate", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). Sets the exact position and / or rotation of one line.")]
    async fn edit_place(&self, p: Parameters<Place>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_place", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). Adds a part and selects it. Returns its id.")]
    async fn edit_add(&self, p: Parameters<AddPart>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_add", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). Colours the selection.")]
    async fn edit_color(&self, p: Parameters<Paint>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_color", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). Deletes the selection.")]
    async fn edit_delete(&self, _p: Parameters<Empty>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_delete", Value::Null).await
    }

    #[tool(description = "Model editor (Edit mode). Copies the selection beside itself and selects the copy.")]
    async fn edit_duplicate(&self, _p: Parameters<Empty>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_duplicate", Value::Null).await
    }

    #[tool(description = "Model editor (Edit mode). `copy`, `cut` or `paste` (paste also across the files of the model).")]
    async fn edit_clipboard(&self, p: Parameters<Action>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_clipboard", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). Moves the selection to another build step, or ends the step after it.")]
    async fn edit_step(&self, p: Parameters<StepChange>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_step", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). Hides or shows parts (display only, never saved).")]
    async fn edit_visibility(&self, p: Parameters<Visible>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_visibility", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). Edits another file of the MPD (a sub-model).")]
    async fn edit_open_file(&self, p: Parameters<OpenFile>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_open_file", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). Undo or redo. Each edit tool is one step.")]
    async fn edit_history(&self, p: Parameters<History>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_history", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). The editor's options for mouse editing.")]
    async fn edit_options(&self, p: Parameters<EditOptions>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_options", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). Searches the LDraw parts library.")]
    async fn edit_find_parts(&self, p: Parameters<FindParts>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_find_parts", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). Turns the editor's camera or frames the selection or the model; then use capture.")]
    async fn edit_view(&self, p: Parameters<EditView>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_view", to_value(&p.0)).await
    }

    #[tool(description = "Notice mode. Adds a page laid out by hand (blocks of pictures and text with arrows). Returns its `page_id` and its page number. The pages are drawn a moment after each change (`app_state` says when).")]
    async fn notice_page_add(&self, p: Parameters<NoticePageAdd>) -> Result<CallToolResult, ErrorData> {
        self.call("notice_page_add", to_value(&p.0)).await
    }

    #[tool(description = "Notice mode. Removes a custom page.")]
    async fn notice_page_remove(&self, p: Parameters<NoticePageRef>) -> Result<CallToolResult, ErrorData> {
        self.call("notice_page_remove", to_value(&p.0)).await
    }

    #[tool(description = "Notice mode. Adds a block (a picture of a camera, a composition or a step; or a text) to a custom page, or replaces the block that has the same id. Read `app_state` for the cameras and compositions a picture can show and for the format of the existing blocks.")]
    async fn notice_block_set(&self, p: Parameters<NoticeBlockSet>) -> Result<CallToolResult, ErrorData> {
        self.call("notice_block_set", to_value(&p.0)).await
    }

    #[tool(description = "Notice mode. Removes a block of a custom page.")]
    async fn notice_block_remove(&self, p: Parameters<NoticeBlockRef>) -> Result<CallToolResult, ErrorData> {
        self.call("notice_block_remove", to_value(&p.0)).await
    }

    #[tool(description = "Notice mode. Shows a page in the window (page number from 1).")]
    async fn notice_show_page(&self, p: Parameters<NoticePage>) -> Result<CallToolResult, ErrorData> {
        self.call("notice_show_page", to_value(&p.0)).await
    }

    #[tool(description = "Notice mode. Writes the whole notice as a PDF (links, outline, searchable text) to a folder the server may write (`--mcp-write`). Refused while the pages are still being drawn: ask again.")]
    async fn notice_export_pdf(&self, p: Parameters<FileArg>) -> Result<CallToolResult, ErrorData> {
        self.call("notice_export_pdf", to_value(&p.0)).await
    }

    #[tool(description = "Notice mode. Saves the notice beside the model; with `path`, also updates that .tsra with the model and its notice.")]
    async fn notice_save(&self, p: Parameters<NoticeSave>) -> Result<CallToolResult, ErrorData> {
        self.call("notice_save", to_value(&p.0)).await
    }

    #[tool(description = "Model editor (Edit mode). Writes the model to a .ldr or .mpd file in a folder the server may write (`--mcp-write`); `overwrite` to replace a file.")]
    async fn edit_save(&self, p: Parameters<FileArg>) -> Result<CallToolResult, ErrorData> {
        self.call("edit_save", to_value(&p.0)).await
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Tessera {}

#[allow(dead_code)]
fn _unused(_: Value) -> Value {
    json!(null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{header, Request, StatusCode};
    use tower_service::Service as _;

    /// A router that answers 200 to anything behind the guard (the MCP service itself needs a window's proxy).
    fn guarded(token: &str) -> axum::Router {
        axum::Router::new().route("/mcp", axum::routing::post(|| async { "ok" })).layer(axum::middleware::from_fn_with_state(std::sync::Arc::new(token.to_string()), guard))
    }

    async fn status(token: &str, headers: &[(&str, &str)]) -> StatusCode {
        let mut req = Request::builder().method("POST").uri("/mcp");
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        guarded(token).call(req.body(Body::empty()).unwrap()).await.unwrap().status()
    }

    #[tokio::test]
    async fn only_the_right_token_gets_in() {
        let t = "a".repeat(64);
        assert_eq!(status(&t, &[]).await, StatusCode::UNAUTHORIZED);
        assert_eq!(status(&t, &[("authorization", "Bearer wrong")]).await, StatusCode::UNAUTHORIZED);
        assert_eq!(status(&t, &[("authorization", &t)]).await, StatusCode::UNAUTHORIZED, "the Bearer scheme is required");
        assert_eq!(status(&t, &[("authorization", &format!("Bearer {t}"))]).await, StatusCode::OK);
    }

    #[tokio::test]
    async fn a_web_page_is_refused_even_with_the_token() {
        let t = "b".repeat(64);
        let auth = format!("Bearer {t}");
        assert_eq!(status(&t, &[(header::AUTHORIZATION.as_str(), &auth), ("origin", "http://evil.example")]).await, StatusCode::FORBIDDEN);
    }

    #[test]
    fn secrets_are_compared_whole() {
        assert!(same_secret(b"abc", b"abc"));
        assert!(!same_secret(b"abc", b"abd") && !same_secret(b"abc", b"ab") && !same_secret(b"", b"a"));
    }

    #[test]
    fn the_client_command_names_the_url_and_the_header() {
        let c = client_command(7878, "tok");
        assert!(c.contains("http://127.0.0.1:7878/mcp") && c.contains("Authorization: Bearer tok"));
    }
}
