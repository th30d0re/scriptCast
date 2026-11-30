use scriptcast_remote::{
    AppState,
    config::{Config, default_path},
    http,
};
use std::{
    env,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::PathBuf,
};

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let (command, config_path) = parse_args()?;
    let config = Config::load(&config_path)?;
    match command.as_str() {
        "print-config" => {
            print!(
                "{}",
                toml::to_string_pretty(&config).map_err(|error| error.to_string())?
            );
            Ok(())
        }
        "check" => {
            let state = AppState::new(config.clone())?;
            let report = state.registry.report();
            println!("bind=127.0.0.1:{}", config.port);
            println!("identity=tailscale-user-login");
            if config.lan {
                println!("lan=0.0.0.0:{} (key)", config.lan_port());
            }
            for root in config.expanded_roots() {
                println!("root={}", root.display());
            }
            println!("episodes_loaded={}", report.loaded);
            println!("directories_skipped={}", report.skipped);
            Ok(())
        }
        "serve" => {
            let address = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), config.port);
            if address.ip() != IpAddr::V4(Ipv4Addr::LOCALHOST) {
                return Err("serve only permits 127.0.0.1".into());
            }
            let lan_port = config.lan_port();
            let lan = config.lan;
            let mut state = AppState::new(config)?;
            if lan {
                let key = scriptcast_remote::config::load_or_create_lan_key(
                    &scriptcast_remote::config::lan_key_path(),
                )?;
                state.lan_key = Some(key.into());
                let lan_address = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), lan_port);
                let lan_listener = tokio::net::TcpListener::bind(lan_address)
                    .await
                    .map_err(|error| format!("bind {lan_address}: {error}"))?;
                eprintln!("local network listening on {lan_address} (key required)");
                let lan_state = state.clone();
                tokio::spawn(async move {
                    if let Err(error) = http::serve_lan(lan_listener, lan_state).await {
                        eprintln!("local network listener stopped: {error}");
                    }
                });
            }
            let listener = tokio::net::TcpListener::bind(address)
                .await
                .map_err(|error| format!("bind {address}: {error}"))?;
            eprintln!("listening on {address}");
            http::serve(listener, state)
                .await
                .map_err(|error| error.to_string())
        }
        _ => Err(usage()),
    }
}

fn parse_args() -> Result<(String, PathBuf), String> {
    let mut command = None;
    let mut config = None;
    let mut args = env::args().skip(1);
    while let Some(argument) = args.next() {
        if argument == "--config" {
            config = Some(PathBuf::from(
                args.next().ok_or("--config requires a path")?,
            ));
        } else if command.is_none() {
            command = Some(argument);
        } else {
            return Err(usage());
        }
    }
    Ok((
        command.ok_or_else(usage)?,
        config.unwrap_or_else(default_path),
    ))
}

fn usage() -> String {
    "usage: scriptcast-remote <serve|check|print-config> [--config PATH]".into()
}
