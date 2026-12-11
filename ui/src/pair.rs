//! QR the iPad or iPhone Duo scans to learn this Mac's remote address.
//!
//! The payload is `scriptcast://pair?url=` plus the percent-encoded
//! `wss://<magicdns>/v1/ws`. The phone accepts that form, or a bare `wss://` URL.

use std::{path::PathBuf, process::Command};

use eframe::egui;

use crate::Browser;

pub fn websocket_endpoint(dns_name: &str) -> String {
    let host = dns_name.trim().trim_end_matches('.');
    format!("wss://{host}/v1/ws")
}

pub fn pairing_payload(websocket_url: &str) -> String {
    format!("scriptcast://pair?url={}", query_encode(websocket_url))
}

fn query_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub fn discover_endpoint() -> Result<String, String> {
    let output = Command::new(tailscale_bin())
        .args(["status", "--json"])
        .output()
        .map_err(|error| format!("Tailscale is not available ({error})"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        let detail = detail.trim();
        return Err(if detail.is_empty() {
            "Tailscale status failed".into()
        } else {
            detail.into()
        });
    }
    let value: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("Tailscale status was not JSON ({error})"))?;
    let name = value
        .get("Self")
        .and_then(|self_| self_.get("DNSName"))
        .and_then(|name| name.as_str())
        .filter(|name| !name.trim().trim_end_matches('.').is_empty())
        .ok_or("Tailscale has no MagicDNS name for this Mac")?;
    Ok(websocket_endpoint(name))
}

/// `ws://<lan-ip>:<lan_port>/v1/ws?k=<key>` when the remote daemon has its
/// local-network listener turned on (`lan = true` in remote.toml).
pub fn discover_lan_endpoint() -> Result<String, String> {
    let support = home().join("Library/Application Support/scriptCast");
    let config_text = std::fs::read_to_string(support.join("remote.toml"))
        .map_err(|error| format!("remote.toml: {error}"))?;
    let config: toml::Table =
        toml::from_str(&config_text).map_err(|error| format!("remote.toml: {error}"))?;
    if config.get("lan").and_then(|value| value.as_bool()) != Some(true) {
        return Err("Local network pairing is off. Set lan = true in remote.toml and restart scriptcast-remote.".into());
    }
    let port = config
        .get("lan_port")
        .and_then(|value| value.as_integer())
        .or_else(|| {
            config
                .get("port")
                .and_then(|value| value.as_integer())
                .map(|port| port + 1)
        })
        .ok_or("remote.toml has no port")?;
    let key = std::fs::read_to_string(support.join("remote-lan-key"))
        .map_err(|_| "No local network key yet. Restart scriptcast-remote.".to_string())?;
    let ip = lan_ip().ok_or("This Mac has no local network address")?;
    Ok(lan_endpoint(&ip, port, key.trim()))
}

pub fn lan_endpoint(ip: &str, port: i64, key: &str) -> String {
    format!("ws://{ip}:{port}/v1/ws?k={key}")
}

fn lan_ip() -> Option<String> {
    ["en0", "en1"].iter().find_map(|interface| {
        let output = Command::new("ipconfig")
            .args(["getifaddr", interface])
            .output()
            .ok()?;
        let ip = String::from_utf8_lossy(&output.stdout).trim().to_string();
        (output.status.success() && !ip.is_empty()).then_some(ip)
    })
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn tailscale_bin() -> PathBuf {
    let app = PathBuf::from("/Applications/Tailscale.app/Contents/MacOS/Tailscale");
    if app.is_file() {
        app
    } else {
        PathBuf::from("tailscale")
    }
}

impl Browser {
    pub(crate) fn open_pair(&mut self) {
        self.pair_open = true;
        if self.pair_endpoint.is_none() {
            self.pair_endpoint = Some(discover_endpoint());
        }
    }

    pub(crate) fn pair_window(&mut self, ctx: &egui::Context) {
        if !self.pair_open {
            return;
        }
        let mut close = false;
        let mode_id = egui::Id::new("pair-mode-lan");
        let mut use_lan = ctx
            .data(|data| data.get_temp::<bool>(mode_id))
            .unwrap_or(false);
        let endpoint = if use_lan {
            let cache = egui::Id::new("pair-lan-endpoint");
            let cached = ctx.data(|data| data.get_temp::<Result<String, String>>(cache));
            Some(cached.unwrap_or_else(|| {
                let found = discover_lan_endpoint();
                ctx.data_mut(|data| data.insert_temp(cache, found.clone()));
                found
            }))
        } else {
            self.pair_endpoint.clone()
        };
        egui::Modal::new(egui::Id::new("pair-ipad"))
            .backdrop_color(crate::theme::BG_SCRIM)
            .show(ctx, |ui| {
                ui.set_min_width(360.0);
                ui.horizontal(|ui| {
                    ui.label(crate::theme::heading("Pair iPad", crate::theme::SECTION_TITLE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("×").clicked() {
                            close = true;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut use_lan, false, "Tailscale");
                    ui.selectable_value(&mut use_lan, true, "Local network");
                });
                if use_lan {
                    ui.label(crate::theme::text(
                        "For devices and simulators on this Wi-Fi without Tailscale. Traffic is not encrypted; the key in the address is the only lock.",
                        crate::theme::CAPTION,
                        crate::theme::TEXT_MUTED,
                    ));
                }
                ui.label(crate::theme::text(
                    "On the iPhone Duo, open scriptCast Remote, tap Pair, and choose Scan QR.",
                    crate::theme::BODY,
                    crate::theme::TEXT_MUTED,
                ));
                match endpoint {
                    Some(Ok(url)) => {
                        let payload = pairing_payload(&url);
                        if let Err(error) = paint_qr(ui, &payload) {
                            ui.label(crate::theme::text(
                                &error,
                                crate::theme::BODY,
                                crate::theme::STATUS_FAILED,
                            ));
                        }
                        ui.label(crate::theme::text(
                            &url,
                            crate::theme::CAPTION,
                            crate::theme::TEXT_PRIMARY,
                        ));
                        if ui.button("Copy address").clicked() {
                            ui.ctx().copy_text(url);
                        }
                    }
                    Some(Err(error)) => {
                        ui.label(crate::theme::text(
                            &error,
                            crate::theme::BODY,
                            crate::theme::STATUS_FAILED,
                        ));
                    }
                    None => {}
                }
                if ui.button("Done").clicked() {
                    close = true;
                }
            });
        ctx.data_mut(|data| data.insert_temp(mode_id, use_lan));
        if close {
            self.pair_open = false;
            ctx.data_mut(|data| {
                data.remove::<Result<String, String>>(egui::Id::new("pair-lan-endpoint"))
            });
        }
    }
}

fn paint_qr(ui: &mut egui::Ui, payload: &str) -> Result<(), String> {
    let code = qrcode::QrCode::new(payload.as_bytes()).map_err(|error| error.to_string())?;
    let width = code.width();
    let dark: Vec<bool> = code
        .to_colors()
        .into_iter()
        .map(|color| color == qrcode::Color::Dark)
        .collect();
    let quiet = 4usize;
    let cells = width + quiet * 2;
    let size = 280.0;
    let cell = size / cells as f32;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, egui::Color32::WHITE);
    for y in 0..width {
        for x in 0..width {
            if dark[y * width + x] {
                let origin =
                    rect.min + egui::vec2((x + quiet) as f32 * cell, (y + quiet) as f32 * cell);
                painter.rect_filled(
                    egui::Rect::from_min_size(origin, egui::vec2(cell + 0.5, cell + 0.5)),
                    0.0,
                    egui::Color32::BLACK,
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{lan_endpoint, pairing_payload, query_encode, websocket_endpoint};

    #[test]
    fn lan_endpoint_carries_the_key() {
        assert_eq!(
            lan_endpoint("192.168.1.5", 8791, "abc"),
            "ws://192.168.1.5:8791/v1/ws?k=abc"
        );
    }

    #[test]
    fn endpoint_drops_the_trailing_dot() {
        assert_eq!(
            websocket_endpoint("mac.tailnet.ts.net."),
            "wss://mac.tailnet.ts.net/v1/ws"
        );
    }

    #[test]
    fn payload_percent_encodes_the_websocket_url() {
        let payload = pairing_payload("wss://mac.tailnet.ts.net/v1/ws");
        assert_eq!(
            payload,
            "scriptcast://pair?url=wss%3A%2F%2Fmac.tailnet.ts.net%2Fv1%2Fws"
        );
        assert_eq!(
            query_encode("wss://mac.tailnet.ts.net/v1/ws"),
            "wss%3A%2F%2Fmac.tailnet.ts.net%2Fv1%2Fws"
        );
    }
}
