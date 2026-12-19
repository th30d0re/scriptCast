use spike_transport::{serve, Config};
use std::{env, net::{IpAddr, Ipv4Addr, SocketAddr}, path::PathBuf};
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut port = 8790; let mut owner = None; let mut token = None; let mut audio_dir = None; let mut args = env::args().skip(1);
    while let Some(arg) = args.next() { match arg.as_str() { "--port" => port = args.next().ok_or("--port needs a value")?.parse()?, "--owner" => owner = Some(args.next().ok_or("--owner needs a value")?), "--token" => token = Some(args.next().ok_or("--token needs a value")?), "--audio-dir" => audio_dir = Some(PathBuf::from(args.next().ok_or("--audio-dir needs a value")?)), _ => return Err(format!("unknown argument: {arg}").into()) } }
    serve(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port), Config { owner: owner.ok_or("--owner is required")?, token: token.ok_or("--token is required")?, audio_dir: audio_dir.ok_or("--audio-dir is required")? }).await?; Ok(())
}
