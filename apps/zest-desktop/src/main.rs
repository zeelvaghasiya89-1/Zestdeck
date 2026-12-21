use anyhow::Result;
use axum::{
    body::Body,
    extract::{Query, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures_util::StreamExt;
use qrcode::{render::svg, QrCode};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use zest_crypto::{generate_pairing_code, NodeIdentity};
use zest_discovery::{MdnsDiscovery, PeerInfo, VisibilityController, EVERYONE_TIMEOUT};
use zest_protocol::{OsType, SessionId, DEFAULT_PORT};
use zest_storage::{resolve_collision, sanitize_relative_path, StorageDb};
use zest_transfer::{detect_lan_ip, start_web_drop_server};

const INDEX_HTML: &str = include_str!("../../zest-app/src/index.html");
const STYLES_CSS: &str = include_str!("../../zest-app/src/styles.css");
const APP_JS: &str = include_str!("../../zest-app/src/app.js");

const DESKTOP_PORT: u16 = 53318;

#[derive(Clone)]
struct AppState {
    identity: Arc<NodeIdentity>,
    visibility: VisibilityController,
    peers: Arc<RwLock<HashMap<String, PeerInfo>>>,
    db: Arc<Mutex<StorageDb>>,
    staging_dir: PathBuf,
}

#[derive(Serialize)]
struct IdentityDto {
    alias: String,
    node_id: String,
    os: String,
    visibility: String,
}

#[derive(Serialize)]
struct PeerDto {
    alias: String,
    os: String,
    addr: String,
    port: u16,
}

#[derive(Serialize)]
struct HistoryDto {
    peer_alias: String,
    total_bytes: u64,
    status: String,
}

#[derive(Serialize)]
struct DropDto {
    file_name: String,
    bytes: u64,
    url: String,
    qr_svg: String,
}

#[derive(Deserialize)]
struct ModeQuery {
    mode: Option<String>,
}

#[derive(Deserialize)]
struct NameQuery {
    name: Option<String>,
}

fn render_qr_svg(data: &str) -> Result<String, String> {
    let code = QrCode::new(data.as_bytes()).map_err(|e| e.to_string())?;
    Ok(code
        .render::<svg::Color<'_>>()
        .min_dimensions(160, 160)
        .dark_color(svg::Color("#0F1115"))
        .light_color(svg::Color("#FFFFFF"))
        .build())
}

async fn index_page() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn styles_css() -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        STYLES_CSS,
    )
        .into_response()
}

async fn app_js() -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        APP_JS,
    )
        .into_response()
}

async fn get_identity(State(state): State<AppState>) -> Json<IdentityDto> {
    let vis = state.visibility.current().await;
    Json(IdentityDto {
        alias: state.identity.alias.clone(),
        node_id: state.identity.node_id.to_hex(),
        os: OsType::current().as_str().to_string(),
        visibility: vis.as_txt_value().to_string(),
    })
}

async fn get_peers(State(state): State<AppState>) -> Json<Vec<PeerDto>> {
    let peers = state.peers.read().await;
    let out = peers
        .values()
        .map(|p| PeerDto {
            alias: p.alias.clone(),
            os: p.os_type.as_str().to_string(),
            addr: p
                .addrs
                .first()
                .map_or_else(|| "unknown".to_string(), ToString::to_string),
            port: p.port,
        })
        .collect();
    Json(out)
}

async fn get_history(State(state): State<AppState>) -> Json<Vec<HistoryDto>> {
    let rows = {
        let Ok(db) = state.db.lock() else {
            return Json(Vec::new());
        };
        db.list_history(20).unwrap_or_default()
    };
    Json(
        rows.into_iter()
            .map(|r| HistoryDto {
                peer_alias: r.peer_alias,
                total_bytes: r.total_bytes,
                status: r.status,
            })
            .collect(),
    )
}

async fn set_visibility(
    State(state): State<AppState>,
    Query(query): Query<ModeQuery>,
) -> impl IntoResponse {
    if query.mode.as_deref() == Some("everyone") {
        state.visibility.enable_everyone_for(EVERYONE_TIMEOUT).await;
    } else {
        state.visibility.set_paired_only().await;
    }
    let vis = state.visibility.current().await;
    Json(serde_json_status(vis.as_txt_value()))
}

fn serde_json_status(mode: &str) -> HashMap<&'static str, String> {
    let mut map = HashMap::new();
    map.insert("visibility", mode.to_string());
    map
}

async fn get_pairing_code() -> impl IntoResponse {
    let mut map = HashMap::new();
    map.insert("code", generate_pairing_code());
    Json(map)
}

async fn create_drop(
    State(state): State<AppState>,
    Query(query): Query<NameQuery>,
    body: Body,
) -> Response {
    let raw_name = query.name.unwrap_or_else(|| "drop.bin".to_string());
    let Ok(clean_rel) = sanitize_relative_path(&raw_name) else {
        return (StatusCode::BAD_REQUEST, "Unsafe filename").into_response();
    };
    let target = resolve_collision(&state.staging_dir.join(&clean_rel));
    if let Some(parent) = target.parent() {
        if let Err(err) = tokio::fs::create_dir_all(parent).await {
            return (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response();
        }
    }

    let mut file = match tokio::fs::File::create(&target).await {
        Ok(f) => f,
        Err(err) => return (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    };
    let mut total_bytes: u64 = 0;
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(bytes) => {
                total_bytes += bytes.len() as u64;
                if let Err(err) = file.write_all(&bytes).await {
                    return (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response();
                }
            }
            Err(err) => return (StatusCode::BAD_REQUEST, err.to_string()).into_response(),
        }
    }
    if let Err(err) = file.flush().await {
        return (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response();
    }

    let file_name = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("drop.bin")
        .to_string();

    let lan_ip = detect_lan_ip();
    let handle = match start_web_drop_server(
        target,
        SocketAddr::from(([0, 0, 0, 0], 0)),
        &lan_ip,
    )
    .await
    {
        Ok(h) => h,
        Err(err) => return (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    };

    let qr_svg = match render_qr_svg(&handle.url) {
        Ok(s) => s,
        Err(err) => return (StatusCode::INTERNAL_SERVER_ERROR, err).into_response(),
    };

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    if let Ok(db) = state.db.lock() {
        let _ = db.record_history(
            SessionId::new(),
            &format!("Web Drop · {file_name}"),
            1,
            total_bytes,
            "Ready",
            now,
        );
    }

    let url = handle.url.clone();
    // Keep server alive in background until app exits.
    std::mem::forget(handle);

    (
        StatusCode::OK,
        Json(DropDto {
            file_name,
            bytes: total_bytes,
            url,
            qr_svg,
        }),
    )
        .into_response()
}

async fn download_apk() -> Response {
    let apk_path = PathBuf::from("dist/ZestDeck.apk");
    match tokio::fs::read(&apk_path).await {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/vnd.android.package-archive".to_string()),
                (header::CONTENT_DISPOSITION, "attachment; filename=\"ZestDeck.apk\"".to_string()),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "ZestDeck.apk not found in dist/").into_response(),
    }
}

#[allow(deprecated)]
#[tokio::main]
async fn main() -> Result<()> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let identity = Arc::new(NodeIdentity::generate(OsType::current())?);
    let visibility = VisibilityController::new();
    let peers: Arc<RwLock<HashMap<String, PeerInfo>>> = Arc::new(RwLock::new(HashMap::new()));
    let staging_dir = std::env::current_dir()?.join(".zestdeck").join("drops");
    tokio::fs::create_dir_all(&staging_dir).await?;
    let db = Arc::new(Mutex::new(StorageDb::open_in_memory()?));

    // Start live mDNS discovery & advertisement.
    if let Ok(mut mdns) = MdnsDiscovery::new(identity.node_id) {
        let _ = mdns.advertise(
            &identity.alias,
            OsType::current(),
            DEFAULT_PORT,
            visibility.current().await,
        );
        if let Ok(mut rx) = mdns.browse() {
            let peers_bg = Arc::clone(&peers);
            tokio::spawn(async move {
                while let Some(peer) = rx.recv().await {
                    peers_bg
                        .write()
                        .await
                        .insert(peer.node_id.to_hex(), peer);
                }
            });
        }
        // Keep daemon alive for the lifetime of the desktop process.
        std::mem::forget(mdns);
    }

    let state = AppState {
        identity: Arc::clone(&identity),
        visibility,
        peers,
        db,
        staging_dir,
    };

    let app = Router::new()
        .route("/", get(index_page))
        .route("/styles.css", get(styles_css))
        .route("/app.js", get(app_js))
        .route("/api/identity", get(get_identity))
        .route("/api/peers", get(get_peers))
        .route("/api/history", get(get_history))
        .route("/api/visibility", post(set_visibility))
        .route("/api/pairing-code", get(get_pairing_code))
        .route("/api/drop", post(create_drop))
        .route("/download-apk", get(download_apk))
        .with_state(state);

    let bind_addr = SocketAddr::from(([127, 0, 0, 1], DESKTOP_PORT));
    let listener = TcpListener::bind(bind_addr).await?;
    let url = format!("http://{bind_addr}");
    println!("ZestDeck Desktop running at {url} ({})", identity.alias);
    println!("Press Ctrl+C to stop.");

    axum::serve(listener, app).await?;
    Ok(())
}
