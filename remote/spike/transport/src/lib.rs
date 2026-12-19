use axum::{
    Json, Router,
    body::Body,
    extract::{
        Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::json;
use std::{net::SocketAddr, path::PathBuf, sync::Arc};
use tower::ServiceExt;
use tower_http::services::ServeFile;

#[derive(Clone)]
pub struct Config {
    pub owner: String,
    pub token: String,
    pub audio_dir: PathBuf,
}
#[derive(Clone)]
struct AppState(Arc<Config>);
fn decode_login(value: &str) -> String {
    let Some(inner) = value
        .strip_prefix("=?utf-8?q?")
        .and_then(|s| s.strip_suffix("?="))
    else {
        return value.into();
    };
    let mut bytes = Vec::new();
    let raw = inner.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'_' {
            bytes.push(b' ');
            i += 1;
        } else if raw[i] == b'=' && i + 2 < raw.len() {
            if let Ok(n) = u8::from_str_radix(&inner[i + 1..i + 3], 16) {
                bytes.push(n);
                i += 3;
            } else {
                bytes.push(raw[i]);
                i += 1;
            }
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}
async fn authorize(
    State(state): State<AppState>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let login = request
        .headers()
        .get("Tailscale-User-Login")
        .and_then(|v| v.to_str().ok())
        .map(decode_login);
    let allowed = login.as_deref() == Some(&state.0.owner);
    eprintln!("remote auth login={login:?} allowed={allowed}");
    if !allowed {
        return StatusCode::FORBIDDEN.into_response();
    }
    request.extensions_mut().insert(login.unwrap());
    next.run(request).await
}
async fn health(headers: HeaderMap) -> impl IntoResponse {
    Json(
        json!({"ok": true, "login": headers.get("Tailscale-User-Login").and_then(|v| v.to_str().ok()).map(decode_login).unwrap_or_default()}),
    )
}
async fn ws(ws: WebSocketUpgrade) -> impl IntoResponse {
    ws.on_upgrade(echo)
}
async fn echo(mut socket: WebSocket) {
    while let Some(Ok(message)) = socket.next().await {
        match message {
            Message::Text(text) => {
                if socket.send(Message::Text(text)).await.is_err() {
                    break;
                }
            }
            Message::Ping(data) => {
                if socket.send(Message::Pong(data)).await.is_err() {
                    break;
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
}
#[derive(Deserialize)]
struct AudioQuery {
    t: String,
}
async fn audio(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Query(query): Query<AudioQuery>,
    request: Request<Body>,
) -> Response {
    if query.t != state.0.token {
        return StatusCode::FORBIDDEN.into_response();
    }
    if name.contains('/') || name.contains("..") {
        return StatusCode::BAD_REQUEST.into_response();
    }
    ServeFile::new(state.0.audio_dir.join(name))
        .oneshot(request)
        .await
        .map(|response| response.map(Body::new))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
pub fn app(config: Config) -> Router {
    let state = AppState(Arc::new(config));
    Router::new()
        .route("/v1/health", get(health))
        .route("/v1/ws", get(ws))
        .route("/v1/audio/{name}", get(audio))
        .layer(middleware::from_fn_with_state(state.clone(), authorize))
        .with_state(state)
}
pub async fn serve(addr: SocketAddr, config: Config) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app(config)).await
}
