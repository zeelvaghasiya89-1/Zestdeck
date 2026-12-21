//! Optional LocalSend v2 REST API compatibility adapter for LAN interop.

use axum::{
    extract::State,
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

/// LocalSend v2 device info response (`/api/localsend/v2/info`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSendInfo {
    pub alias: String,
    pub version: String,
    pub device_model: String,
    pub device_type: String,
    pub fingerprint: String,
    pub download: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepareUploadRequest {
    pub files: HashMap<String, LocalSendFileInfo>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSendFileInfo {
    pub id: String,
    pub file_name: String,
    pub size: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepareUploadResponse {
    pub session_id: String,
    pub files: HashMap<String, String>,
}

#[derive(Clone)]
pub struct LocalSendState {
    pub info: LocalSendInfo,
    pub pending_tokens: Arc<RwLock<HashMap<String, String>>>,
}

async fn info_handler(State(state): State<LocalSendState>) -> impl IntoResponse {
    (StatusCode::OK, Json(state.info))
}

async fn prepare_upload_handler(
    State(state): State<LocalSendState>,
    Json(req): Json<PrepareUploadRequest>,
) -> impl IntoResponse {
    let session_id = Uuid::new_v4().to_string();
    let mut tokens = HashMap::new();
    let mut pending = state.pending_tokens.write().await;
    for (id, meta) in req.files {
        let token = Uuid::new_v4().simple().to_string();
        pending.insert(format!("{session_id}:{id}"), meta.file_name);
        tokens.insert(id, token);
    }
    (
        StatusCode::OK,
        Json(PrepareUploadResponse {
            session_id,
            files: tokens,
        }),
    )
}

/// Build an Axum router exposing LocalSend v2 discovery/prepare endpoints.
#[must_use]
pub fn localsend_v2_router(info: LocalSendInfo) -> Router {
    let state = LocalSendState {
        info,
        pending_tokens: Arc::new(RwLock::new(HashMap::new())),
    };
    Router::new()
        .route("/api/localsend/v2/info", get(info_handler))
        .route("/api/localsend/v2/prepare-upload", post(prepare_upload_handler))
        .with_state(state)
}
