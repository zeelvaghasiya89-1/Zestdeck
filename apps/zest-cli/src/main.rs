use anyhow::Result;
use clap::{Parser, Subcommand};
use indicatif::{ProgressBar, ProgressStyle};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use zest_crypto::NodeIdentity;
use zest_discovery::{MdnsDiscovery};
use zest_protocol::{OsType, DEFAULT_PORT};
use zest_transfer::{
    collect_directory_files, detect_lan_ip, receive_once_tcp, send_batch_parallel, send_file_tcp,
    start_web_drop_server, TransferProgress,
};

#[derive(Parser)]
#[command(name = "zest", about = "ZestDeck — offline-first local file transfer CLI")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Upload files to a local Web Drop. Read the private invitation from standard input.
    SendLink {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    /// Discover nearby ZestDeck peers via mDNS.
    Discover {
        /// Seconds to listen before exiting.
        #[arg(long, default_value_t = 10)]
        timeout: u64,
    },
    /// Send a file over TLS 1.3 TCP to a peer address.
    Send {
        /// Path to the file to send.
        path: PathBuf,
        /// Target peer socket address (e.g. 192.168.1.42:53317).
        #[arg(long)]
        to: SocketAddr,
    },
    /// Send all files inside a folder in parallel over TLS 1.3 TCP streams.
    SendBatch {
        /// Folder path containing files to send.
        dir: PathBuf,
        /// Target peer socket address (e.g. 192.168.1.42:53317).
        #[arg(long)]
        to: SocketAddr,
        /// Number of concurrent TLS 1.3 TCP streams (1-16).
        #[arg(long, default_value_t = 4)]
        parallel: usize,
    },
    /// Receive a single incoming file over TLS 1.3 TCP.
    Receive {
        /// Port to listen on.
        #[arg(long, default_value_t = DEFAULT_PORT)]
        port: u16,
        /// Directory to save received files into.
        #[arg(long, default_value = ".")]
        dir: PathBuf,
    },
    /// Serve a file via Tier 3 No-App Web Drop and print a QR code.
    Drop {
        /// Path to the file to share.
        path: PathBuf,
        /// Port for the temporary HTTP drop server (0 = random).
        #[arg(long, default_value_t = 0)]
        port: u16,
        /// Host IP shown in the QR code URL (auto-detected if omitted).
        #[arg(long)]
        host: Option<String>,
    },
    /// Show this device's generated identity alias and Node ID.
    Whoami,
}

#[allow(deprecated)]
#[tokio::main]
async fn main() -> Result<()> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();
    let identity = Arc::new(NodeIdentity::generate(OsType::current())?);

    match cli.command {
        Commands::SendLink { paths } => {
            eprintln!("Paste a local Drop Link from a trusted device:");
            let mut input = String::new();
            std::io::stdin().read_line(&mut input)?;
            let room = zest_transfer::invitation::Invitation::parse(&input)
                .ok_or_else(|| anyhow::anyhow!("Invalid local Drop Link"))?;
            for path in paths {
                room.upload(&path).await.map_err(anyhow::Error::msg)?;
                println!("Sent {}", path.display());
            }
        }
        Commands::Whoami => {
            println!("Alias   : {}", identity.alias);
            println!("Node ID : {}", identity.node_id);
            println!("OS      : {}", OsType::current().as_str());
        }
        Commands::Discover { timeout } => {
            let mdns = MdnsDiscovery::new(identity.node_id)?;
            let mut seen = std::collections::HashSet::new();
            let mut rx = mdns.browse()?;
            println!("Scanning for ZestDeck peers for {timeout}s...");
            let deadline = tokio::time::sleep(std::time::Duration::from_secs(timeout));
            tokio::pin!(deadline);
            loop {
                tokio::select! {
                    () = &mut deadline => break,
                    maybe_peer = rx.recv() => {
                        if let Some(peer) = maybe_peer {
                            if !seen.insert(peer.node_id.to_hex()) { continue; }
                            println!(
                                "Found: {} ({}) at {:?}:{}",
                                peer.alias,
                                peer.os_type.as_str(),
                                peer.addrs,
                                peer.port
                            );
                        } else {
                            break;
                        }
                    }
                }
            }
            mdns.shutdown();
        }
        Commands::Send { path, to } => {
            let meta = tokio::fs::metadata(&path).await?;
            let pb = ProgressBar::new(meta.len());
            if let Ok(style) = ProgressStyle::with_template(
                "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {bytes}/{total_bytes} ({bytes_per_sec})",
            ) {
                pb.set_style(style.progress_chars("#>-"));
            }

            let (tx, mut rx) = mpsc::channel::<TransferProgress>(32);
            let pb_clone = pb.clone();
            let ui_task = tokio::spawn(async move {
                while let Some(p) = rx.recv().await {
                    pb_clone.set_position(p.bytes_transferred);
                }
            });

            let ack = send_file_tcp(&identity, to, &path, Some(tx)).await?;
            let _ = ui_task.await;
            pb.finish_with_message("done");
            println!(
                "Verified! Saved remotely as: {}",
                ack.saved_name.unwrap_or_else(|| "file".into())
            );
        }
        Commands::SendBatch { dir, to, parallel } => {
            let discovered = collect_directory_files(&dir)?;
            if discovered.is_empty() {
                println!("No files found in {}", dir.display());
                return Ok(());
            }
            let paths: Vec<PathBuf> = discovered.into_iter().map(|f| f.full_path).collect();
            println!(
                "Sending {} file(s) to {} using {} parallel TLS 1.3 stream(s)...",
                paths.len(),
                to,
                parallel.clamp(1, 16)
            );
            let results =
                send_batch_parallel(Arc::clone(&identity), to, paths, parallel, None).await;
            let ok_count = results.iter().filter(|r| r.result.is_ok()).count();
            let err_count = results.len() - ok_count;
            println!("Batch complete: {ok_count} verified, {err_count} failed.");
        }
        Commands::Receive { port, dir } => {
            let bind_addr = SocketAddr::from(([0, 0, 0, 0], port));
            let listener = TcpListener::bind(bind_addr).await?;
            println!(
                "Listening as {} on {} (saving to {})...",
                identity.alias,
                listener.local_addr()?,
                dir.display()
            );
            let saved = receive_once_tcp(Arc::clone(&identity), &listener, &dir).await?;
            println!("Received and BLAKE3-verified: {}", saved.display());
        }
        Commands::Drop { path, port, host } => {
            let bind_addr = SocketAddr::from(([0, 0, 0, 0], port));
            let public_host = host.unwrap_or_else(detect_lan_ip);
            let handle = start_web_drop_server(path, bind_addr, &public_host).await?;
            println!("ZestDeck Web Drop active!");
            println!("URL: {}\n", handle.url);
            println!("{}", handle.qr_ascii);
            println!("Press Ctrl+C to stop.");
            tokio::signal::ctrl_c().await?;
            handle.shutdown();
        }
    }

    Ok(())
}
