use axum::{
    body::Body,
    extract::State,
    http::Request,
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::AppState;

pub const HEADER: &str = "Tailscale-User-Login";

pub fn decode_login(value: &str) -> String {
    let Some(inner) = value
        .strip_prefix("=?utf-8?q?")
        .and_then(|value| value.strip_suffix("?="))
    else {
        return value.into();
    };
    let raw = inner.as_bytes();
    let mut decoded = Vec::with_capacity(raw.len());
    let mut index = 0;
    while index < raw.len() {
        if raw[index] == b'_' {
            decoded.push(b' ');
            index += 1;
        } else if raw[index] == b'=' && index + 2 < raw.len() {
            if let Ok(byte) = u8::from_str_radix(&inner[index + 1..index + 3], 16) {
                decoded.push(byte);
                index += 3;
            } else {
                decoded.push(raw[index]);
                index += 1;
            }
        } else {
            decoded.push(raw[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

pub async fn authorize(
    State(state): State<AppState>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let login = request
        .headers()
        .get(HEADER)
        .and_then(|value| value.to_str().ok())
        .map(decode_login);
    if login.as_deref() != Some(state.config.owner_login.as_str()) {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    }
    request.extensions_mut().insert(login.unwrap());
    next.run(request).await
}

pub const KEY_HEADER: &str = "X-ScriptCast-Key";

/// Local-network gate. The Tailscale header is ignored here: anyone on the
/// LAN could forge it. Only the shared key, as a header or `k` query item,
/// lets a request through, and it is then treated as the owner.
pub async fn authorize_key(
    State(state): State<AppState>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let Some(expected) = state.lan_key.as_deref() else {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    };
    let from_header = request
        .headers()
        .get(KEY_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let from_query = request.uri().query().and_then(|query| {
        query.split('&').find_map(|pair| pair.strip_prefix("k=").map(str::to_string))
    });
    let matches = [from_header, from_query]
        .into_iter()
        .flatten()
        .any(|key| constant_time_eq(key.as_bytes(), expected.as_bytes()));
    if !matches {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    }
    request
        .extensions_mut()
        .insert(state.config.owner_login.clone());
    next.run(request).await
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::decode_login;

    fn allowed(header: Option<&str>, owner: &str) -> bool {
        header.map(decode_login).as_deref() == Some(owner)
    }

    #[test]
    fn identity_cases() {
        assert!(!allowed(None, "owner@example.com"));
        assert!(!allowed(Some("other@example.com"), "owner@example.com"));
        assert_eq!(decode_login("owner@example.com"), "owner@example.com");
        assert_eq!(
            decode_login("=?utf-8?q?Emmanuel_D=C3=A9carie?="),
            "Emmanuel Décarie"
        );
    }
}
