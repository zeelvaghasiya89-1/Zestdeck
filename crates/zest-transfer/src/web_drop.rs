use crate::error::EngineError;
use axum::{
    body::Body,
    extract::{Path as AxumPath, Query, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Router,
};
use futures_util::StreamExt;
use qrcode::{render::unicode, QrCode};
use serde::Deserialize;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio_util::io::ReaderStream;
use uuid::Uuid;
use zest_storage::{resolve_collision, sanitize_relative_path};

/// A single file shared inside a Tier 3 Web Drop / Group Room.
#[derive(Debug, Clone)]
pub struct SharedFile {
    pub id: usize,
    pub path: PathBuf,
    pub display_name: String,
    pub byte_size: u64,
}

#[derive(Clone)]
struct WebDropState {
    uploads: tokio::sync::broadcast::Sender<(String, u64)>,
    files: Vec<SharedFile>,
    shared_text: Option<String>,
    upload_dir: PathBuf,
    token: String,
}

#[derive(Deserialize)]
struct TokenQuery {
    token: Option<String>,
    name: Option<String>,
}

/// Handle to a running Tier 3 ephemeral Web Drop / Group Room server.
pub struct WebDropHandle {
    uploads: tokio::sync::broadcast::Sender<(String, u64)>,
    pub local_addr: SocketAddr,
    pub token: String,
    pub url: String,
    pub qr_ascii: String,
    shutdown_tx: Option<tokio::sync::oneshot::Sender<()>>,
}

impl WebDropHandle {
    /// Subscribe to completed browser uploads while this room is active.
    pub fn uploads(&self) -> tokio::sync::broadcast::Receiver<(String, u64)> {
        self.uploads.subscribe()
    }
    pub fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

/// Detect the host's primary LAN/hotspot IPv4 address using the OS routing table
/// (no network packet is actually transmitted). Falls back to `127.0.0.1` if offline.
#[must_use]
pub fn detect_lan_ip() -> String {
    let probe = std::net::UdpSocket::bind("0.0.0.0:0").ok();
    if let Some(sock) = probe {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip();
                if !ip.is_loopback() && !ip.is_unspecified() {
                    return ip.to_string();
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

/// Render a URL as a compact ASCII/Unicode QR code suitable for terminal output.
pub fn render_qr_ascii(data: &str) -> Result<String, EngineError> {
    let code = QrCode::new(data.as_bytes()).map_err(|e| EngineError::WebDrop(e.to_string()))?;
    let image = code
        .render::<unicode::Dense1x2>()
        .dark_color(unicode::Dense1x2::Light)
        .light_color(unicode::Dense1x2::Dark)
        .build();
    Ok(image)
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn human_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

async fn index_handler(
    State(state): State<Arc<WebDropState>>,
    Query(query): Query<TokenQuery>,
) -> Response {
    if query.token.as_deref() != Some(state.token.as_str()) {
        return (
            StatusCode::FORBIDDEN,
            "Invalid or missing ZestDeck drop token",
        )
            .into_response();
    }

    let token = &state.token;
    let mut files_html = String::new();
    for f in &state.files {
        let safe_name = escape_html(&f.display_name);
        let size_label = human_bytes(f.byte_size);
        let dl_url = format!("/download/{}?token={token}", f.id);
        files_html.push_str(&format!(
            r##"<div class="item">
  <div class="item-meta">
    <div class="item-name">{safe_name}</div>
    <div class="item-size">{size_label}</div>
  </div>
  <a class="btn-sm" href="{dl_url}">Download</a>
</div>"##
        ));
    }

    let text_section = match &state.shared_text {
        Some(text) if !text.is_empty() => {
            let escaped = escape_html(text);
            format!(
                r##"<div class="text-box">
  <div class="text-label">SHARED TEXT / LINK</div>
  <pre id="shared-text">{escaped}</pre>
  <button class="btn-sm" id="copy-text" type="button">Copy Text</button>
</div>"##
            )
        }
        _ => String::new(),
    };

    let mode_label = if state.files.len() > 1 {
        format!("Group Room · {} files", state.files.len())
    } else if state.shared_text.is_some() && state.files.is_empty() {
        "Text / Link Drop".to_string()
    } else {
        "Local Web Drop".to_string()
    };

    let html = format!(
        r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>ZestDeck Drop</title>
  <style>
    * {{ box-sizing: border-box; }}
    body {{ margin: 0; font-family: system-ui, -apple-system, sans-serif; background: #0F1115; color: #F8F9FA; display: grid; place-items: center; min-height: 100vh; padding: 16px; }}
    .card {{ background: #181B22; border: 1px solid #2A2F3A; border-radius: 20px; padding: 26px; max-width: 500px; width: 100%; box-shadow: 0 24px 64px rgba(0,0,0,0.45); }}
    .badge {{ display: inline-flex; align-items: center; gap: 6px; font-size: 12px; font-weight: 600; color: #10B981; background: rgba(16,185,129,0.12); padding: 4px 10px; border-radius: 999px; margin-bottom: 12px; }}
    h1 {{ margin: 0 0 16px; font-size: 22px; background: linear-gradient(135deg, #FF6B00, #FF9E2C); -webkit-background-clip: text; -webkit-text-fill-color: transparent; }}
    .list {{ display: flex; flex-direction: column; gap: 10px; margin-bottom: 18px; }}
    .item {{ display: flex; align-items: center; justify-content: space-between; gap: 12px; background: #0F1115; border: 1px solid #2A2F3A; border-radius: 12px; padding: 12px 14px; }}
    .item-meta {{ min-width: 0; flex: 1; }}
    .item-name {{ font-size: 14px; font-weight: 600; word-break: break-all; }}
    .item-size {{ font-size: 12px; color: #8B92A5; font-family: ui-monospace, SFMono-Regular, monospace; margin-top: 2px; }}
    .btn-sm {{ background: linear-gradient(135deg, #FF6B00, #FF9E2C); color: #0F1115; font-weight: 700; font-size: 13px; text-decoration: none; border: none; padding: 9px 16px; border-radius: 10px; cursor: pointer; white-space: nowrap; }}
    .text-box {{ background: #0F1115; border: 1px solid #2A2F3A; border-radius: 12px; padding: 14px; margin-bottom: 18px; }}
    .text-label {{ font-size: 11px; color: #FF9E2C; font-weight: 700; letter-spacing: 0.05em; margin-bottom: 8px; }}
    pre {{ margin: 0 0 12px; white-space: pre-wrap; word-break: break-word; font-family: ui-monospace, SFMono-Regular, monospace; font-size: 13px; color: #F8F9FA; }}
    .drop {{ border: 2px dashed #2A2F3A; border-radius: 14px; padding: 18px; text-align: center; color: #8B92A5; cursor: pointer; transition: border-color 0.15s, color 0.15s; font-size: 14px; }}
    .drop.over {{ border-color: #FF6B00; color: #F8F9FA; }}
    .status {{ margin-top: 10px; font-size: 13px; color: #10B981; min-height: 18px; text-align: center; }}
  </style>
</head>
<body>
  <div class="card">
    <div class="badge">● {mode_label}</div>
    <h1>ZestDeck Drop</h1>
    {text_section}
    <div class="list">{files_html}</div>
    <div class="drop" id="drop">
      Choose files or drop them here to send
      <input type="file" id="file" multiple hidden />
    </div>
    <div class="status" id="status"></div>
  </div>
  <script>
    const token = "{token}";
    const drop = document.getElementById("drop");
    const input = document.getElementById("file");
    const status = document.getElementById("status");
    const copyBtn = document.getElementById("copy-text");
    if (copyBtn) {{
      copyBtn.onclick = async () => {{
        const txt = document.getElementById("shared-text").innerText;
        try {{ await navigator.clipboard.writeText(txt); }}
        catch {{
          const field = document.createElement("textarea");
          field.value = txt; document.body.appendChild(field); field.select();
          const copied = document.execCommand("copy"); field.remove();
          if (!copied) {{ copyBtn.textContent = "Select text to copy"; return; }}
        }}
        copyBtn.textContent = "Copied!";
        setTimeout(() => copyBtn.textContent = "Copy Text", 1500);
      }};
    }}
    async function uploadFiles(fileList) {{
      for (const file of fileList) {{
        status.style.color = "#FF9E2C";
        status.textContent = "Sending " + file.name + "...";
        const res = await fetch("/upload?token=" + encodeURIComponent(token) + "&name=" + encodeURIComponent(file.name), {{
          method: "POST",
          body: file,
        }});
        if (!res.ok) {{
          status.style.color = "#EF4444";
          status.textContent = "Failed: " + file.name + " (" + res.status + ")";
          return;
        }}
      }}
      status.style.color = "#10B981";
      status.textContent = "Sent " + fileList.length + " file(s) to PC!";
    }}
    drop.onclick = () => input.click();
    input.onchange = () => {{ const files = Array.from(input.files); input.value = ""; if (files.length) uploadFiles(files); }};
    drop.ondragover = (e) => {{ e.preventDefault(); drop.classList.add("over"); }};
    drop.ondragleave = () => drop.classList.remove("over");
    drop.ondrop = (e) => {{
      e.preventDefault();
      drop.classList.remove("over");
      if (e.dataTransfer.files.length) uploadFiles(e.dataTransfer.files);
    }};
  </script>
</body>
</html>"##
    );
    Html(html).into_response()
}

async fn stream_file_response(file: &SharedFile) -> Response {
    let f = match tokio::fs::File::open(&file.path).await {
        Ok(f) => f,
        Err(err) => {
            return (StatusCode::NOT_FOUND, format!("File unavailable: {err}")).into_response()
        }
    };
    let content_len = f.metadata().await.map_or(0, |m| m.len());
    // 256 KiB streaming buffer (64x fewer syscalls than ReaderStream's 4 KiB default).
    let stream = ReaderStream::with_capacity(f, 256 * 1024);
    let body = Body::from_stream(stream);
    let safe_file_name = file
        .display_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("download.bin")
        .replace('"', "_");
    let disposition = format!("attachment; filename=\"{safe_file_name}\"");

    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CONTENT_LENGTH, content_len.to_string()),
        ],
        body,
    )
        .into_response()
}

/// Backward-compatible single-file download route (`/download?token=...`).
async fn download_first_handler(
    State(state): State<Arc<WebDropState>>,
    Query(query): Query<TokenQuery>,
) -> Response {
    if query.token.as_deref() != Some(state.token.as_str()) {
        return (
            StatusCode::FORBIDDEN,
            "Invalid or missing ZestDeck drop token",
        )
            .into_response();
    }
    let Some(first) = state.files.first() else {
        return (StatusCode::NOT_FOUND, "No file available").into_response();
    };
    stream_file_response(first).await
}

/// Group-room per-file download route (`/download/:id?token=...`).
async fn download_by_id_handler(
    State(state): State<Arc<WebDropState>>,
    AxumPath(id): AxumPath<usize>,
    Query(query): Query<TokenQuery>,
) -> Response {
    if query.token.as_deref() != Some(state.token.as_str()) {
        return (
            StatusCode::FORBIDDEN,
            "Invalid or missing ZestDeck drop token",
        )
            .into_response();
    }
    let Some(file) = state.files.iter().find(|f| f.id == id) else {
        return (StatusCode::NOT_FOUND, "File not found").into_response();
    };
    stream_file_response(file).await
}

/// Stream incoming browser/phone upload straight to disk inside `upload_dir`.
async fn upload_handler(
    State(state): State<Arc<WebDropState>>,
    Query(query): Query<TokenQuery>,
    body: Body,
) -> Response {
    if query.token.as_deref() != Some(state.token.as_str()) {
        return (
            StatusCode::FORBIDDEN,
            "Invalid or missing ZestDeck drop token",
        )
            .into_response();
    }

    let raw_name = query.name.unwrap_or_else(|| "upload.bin".to_string());
    let Ok(clean_rel) = sanitize_relative_path(&raw_name) else {
        return (StatusCode::BAD_REQUEST, "Unsafe filename").into_response();
    };
    if clean_rel.components().count() != 1 {
        return (StatusCode::BAD_REQUEST, "Expected a filename").into_response();
    }
    let original = state.upload_dir.join(clean_rel);
    let target = resolve_collision(&original);
    if let Some(parent) = target.parent() {
        if let Err(err) = tokio::fs::create_dir_all(parent).await {
            return (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response();
        }
    }

    // A cancelled request must not leave a partial file under its advertised name.
    struct Partial(PathBuf);
    impl Drop for Partial {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let tmp = Partial(
        state
            .upload_dir
            .join(format!(".zd-{}.part", Uuid::new_v4())),
    );
    let mut file = match tokio::fs::File::create_new(&tmp.0).await {
        Ok(f) => f,
        Err(err) => return (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    };
    let mut bytes = 0u64;
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        let Ok(chunk) = chunk else {
            return (StatusCode::BAD_REQUEST, "Interrupted upload").into_response();
        };
        if let Err(e) = file.write_all(&chunk).await {
            return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
        }
        bytes += chunk.len() as u64;
    }
    if let Err(e) = file.flush().await {
        return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
    }
    drop(file);
    let mut saved = target;
    // A concurrent upload may have claimed the first name during streaming.
    loop {
        match tokio::fs::hard_link(&tmp.0, &saved).await {
            Ok(()) => break,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                saved = resolve_collision(&original)
            }
            Err(_) => {
                // Removable media may not support hard links.
                if saved.exists() {
                    return (StatusCode::CONFLICT, "Filename already in use").into_response();
                }
                if let Err(e) = tokio::fs::rename(&tmp.0, &saved).await {
                    return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
                }
                break;
            }
        }
    }
    let _ = state.uploads.send((
        saved
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        bytes,
    ));
    (StatusCode::CREATED, "Upload received").into_response()
}

/// Start an ephemeral Tier 3 Axum Web Drop server for a single file.
pub async fn start_web_drop_server(
    file_path: PathBuf,
    bind_addr: SocketAddr,
    public_host: &str,
) -> Result<WebDropHandle, EngineError> {
    if !file_path.is_file() {
        return Err(EngineError::WebDrop(format!(
            "file does not exist: {}",
            file_path.display()
        )));
    }
    let display_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("download.bin")
        .to_string();
    let byte_size = std::fs::metadata(&file_path).map_or(0, |m| m.len());
    let upload_dir = file_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
        .join("received");

    start_group_drop_server(
        vec![SharedFile {
            id: 0,
            path: file_path,
            display_name,
            byte_size,
        }],
        None,
        upload_dir,
        bind_addr,
        public_host,
    )
    .await
}

/// Start a multi-file **1-to-Many Offline Group Room** (and/or shared text/link drop) server.
pub async fn start_group_drop_server(
    files: Vec<SharedFile>,
    shared_text: Option<String>,
    upload_dir: PathBuf,
    bind_addr: SocketAddr,
    public_host: &str,
) -> Result<WebDropHandle, EngineError> {
    let token = Uuid::new_v4().simple().to_string();
    let (uploads, _) = tokio::sync::broadcast::channel(128);
    let state = Arc::new(WebDropState {
        uploads: uploads.clone(),
        files,
        shared_text,
        upload_dir,
        token: token.clone(),
    });

    let app = Router::new()
        .route("/", get(index_handler))
        .route("/download", get(download_first_handler))
        .route("/download/:id", get(download_by_id_handler))
        .route("/upload", post(upload_handler))
        .with_state(state);

    let listener = TcpListener::bind(bind_addr).await?;
    let local_addr = listener.local_addr()?;
    let url = format!("http://{public_host}:{}/?token={token}", local_addr.port());
    let qr_ascii = render_qr_ascii(&url)?;

    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    tokio::spawn(async move {
        let server = axum::serve(listener, app).with_graceful_shutdown(async move {
            let _ = shutdown_rx.await;
        });
        let _ = server.await;
    });

    Ok(WebDropHandle {
        uploads,
        local_addr,
        token,
        url,
        qr_ascii,
        shutdown_tx: Some(shutdown_tx),
    })
}

#[cfg(test)]
mod upload_tests {
    use super::*;

    #[tokio::test]
    async fn report_complete_uploads_only() {
        let folder = std::env::temp_dir().join(format!("zd-web-{}", Uuid::new_v4()));
        let room = start_group_drop_server(
            vec![],
            None,
            folder.clone(),
            SocketAddr::from(([127, 0, 0, 1], 0)),
            "127.0.0.1",
        )
        .await
        .unwrap();
        let mut events = room.uploads();
        let uri = room.url.replace("/?", "/upload?") + "&name=sample.txt";
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        for name in ["sample.txt", "sample (1).txt"] {
            let response = client.post(&uri).body("test").send().await.unwrap();
            assert_eq!(response.status(), StatusCode::CREATED);
            assert_eq!(events.try_recv().unwrap(), (name.to_owned(), 4));
            assert_eq!(std::fs::read(folder.join(name)).unwrap(), b"test");
        }
        let mut socket = tokio::net::TcpStream::connect(room.local_addr)
            .await
            .unwrap();
        socket.write_all(format!("POST /upload?token={}&name=incomplete HTTP/1.1\r\nHost: localhost\r\nContent-Length: 1000\r\nConnection: close\r\n\r\nshort",room.token).as_bytes()).await.unwrap();
        socket.shutdown().await.unwrap();
        let mut discard = Vec::new();
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            tokio::io::AsyncReadExt::read_to_end(&mut socket, &mut discard),
        )
        .await
        .unwrap();
        room.shutdown();
        assert!(events.try_recv().is_err());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
        for name in ["sample.txt", "sample (1).txt"] {
            std::fs::remove_file(folder.join(name)).unwrap();
        }
        std::fs::remove_dir(folder).unwrap();
    }
}
