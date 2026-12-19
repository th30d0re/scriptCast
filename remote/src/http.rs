use axum::{
    Json, Router,
    body::Body,
    extract::{Extension, Path, Query, State, ws::WebSocketUpgrade},
    http::{Request, StatusCode, header},
    middleware,
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::json;
use std::{collections::HashMap, path::Path as FsPath};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::{AppState, identity, session};

pub fn app(state: AppState) -> Router {
    routes()
        .layer(middleware::from_fn_with_state(
            state.clone(),
            identity::authorize,
        ))
        .with_state(state)
}

/// The same routes for the local-network listener, gated by the shared key.
pub fn lan_app(state: AppState) -> Router {
    routes()
        .layer(middleware::from_fn_with_state(
            state.clone(),
            identity::authorize_key,
        ))
        .with_state(state)
}

fn routes() -> Router<AppState> {
    Router::new()
        .route("/v1/health", get(health))
        .route("/v1/ws", get(ws))
        .route("/v1/episodes/{episode_id}/turns/{index}/audio", get(audio))
        .route("/v1/episodes/{episode_id}/stills/{name}", get(still))
}

async fn health(Extension(login): Extension<String>) -> Json<serde_json::Value> {
    Json(json!({"ok": true, "login": login}))
}

async fn ws(State(state): State<AppState>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.on_upgrade(move |socket| session::run(socket, state))
}

async fn audio(
    State(state): State<AppState>,
    Path((episode_id, index)): Path<(String, usize)>,
    Query(query): Query<HashMap<String, String>>,
    request: Request<Body>,
) -> Response {
    if !valid_token(&state, query.get("t")) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(entry) = state.registry.get(&episode_id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(turn) = entry.episode.turns.iter().find(|turn| turn.index == index) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let dir = entry.episode.dir.clone();
    let paths = turn.wav_paths.clone();
    match paths.as_slice() {
        [] => StatusCode::NOT_FOUND.into_response(),
        [path] => serve_bounded_file(&dir, path, request, Some("audio/wav")).await,
        // The client loads one URL per turn, so a turn with several rendered
        // chunks is served as one joined file.
        _ => {
            for path in &paths {
                if !is_inside(&dir, path) {
                    return StatusCode::NOT_FOUND.into_response();
                }
            }
            let joined = tokio::task::spawn_blocking(move || crate::wav::joined_file(&paths)).await;
            match joined {
                Ok(Ok(path)) => serve_file(&path, request, Some("audio/wav")).await,
                Ok(Err(error)) => {
                    eprintln!("joining turn audio failed: {error}");
                    StatusCode::INTERNAL_SERVER_ERROR.into_response()
                }
                Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            }
        }
    }
}

async fn still(
    State(state): State<AppState>,
    Path((episode_id, name)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
    request: Request<Body>,
) -> Response {
    if !valid_token(&state, query.get("t")) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if name.is_empty()
        || name == "."
        || name.contains("..")
        || FsPath::new(&name).components().count() != 1
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(entry) = state.registry.get(&episode_id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let stills = entry.episode.dir.join("stills");
    let path = stills.join(name);
    serve_bounded_file(&stills, &path, request, None).await
}

fn valid_token(state: &AppState, token: Option<&String>) -> bool {
    token.is_some_and(|token| state.tokens.contains(token))
}

fn is_inside(boundary: &FsPath, path: &FsPath) -> bool {
    match (std::fs::canonicalize(boundary), std::fs::canonicalize(path)) {
        (Ok(boundary), Ok(path)) => path.starts_with(boundary) && path.is_file(),
        _ => false,
    }
}

async fn serve_bounded_file(
    boundary: &FsPath,
    path: &FsPath,
    request: Request<Body>,
    content_type: Option<&'static str>,
) -> Response {
    if !is_inside(boundary, path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    serve_file(path, request, content_type).await
}

async fn serve_file(
    path: &FsPath,
    request: Request<Body>,
    content_type: Option<&'static str>,
) -> Response {
    let mut response = match ServeFile::new(path.to_path_buf()).oneshot(request).await {
        Ok(response) => response.map(Body::new),
        Err(error) => {
            eprintln!("file response failed: {error}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    response.headers_mut().insert(
        header::ACCEPT_RANGES,
        header::HeaderValue::from_static("bytes"),
    );
    if let Some(content_type) = content_type {
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static(content_type),
        );
    }
    response
}

pub async fn serve(listener: tokio::net::TcpListener, state: AppState) -> std::io::Result<()> {
    axum::serve(listener, app(state)).await
}

pub async fn serve_lan(listener: tokio::net::TcpListener, state: AppState) -> std::io::Result<()> {
    axum::serve(listener, lan_app(state)).await
}
