// SPDX-License-Identifier: GPL-3.0-or-later
//! `clipnote-server` command line.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use clap::{Parser, Subcommand};

use clipnote_server::{Config, Server};

#[derive(Parser)]
#[command(name = "clipnote-server", version, about = "Real-time sync server for ClipNote")]
struct Cli {
    /// Address to listen on. Keep it on loopback and let a reverse proxy
    /// terminate TLS.
    #[arg(long, default_value = "127.0.0.1:8787")]
    listen: String,
    /// Where the database and image blocks live.
    #[arg(long, default_value = "./data")]
    data_dir: PathBuf,
    /// Read the access key from this file instead of generating one.
    #[arg(long)]
    key_file: Option<PathBuf>,
    /// Days of change log to keep. A device that falls further behind is sent
    /// a snapshot instead.
    #[arg(long, default_value_t = 30)]
    log_days: u64,
    /// Days to remember an entry as deleted, so an offline device cannot push
    /// it back.
    #[arg(long, default_value_t = 180)]
    tombstone_days: u64,
    /// Largest single entry, in bytes.
    #[arg(long)]
    max_entry_bytes: Option<usize>,
    /// Largest image data block, in bytes.
    #[arg(long)]
    max_blob_bytes: Option<usize>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Show or replace the access key.
    Key {
        #[command(subcommand)]
        action: KeyAction,
    },
    /// List devices that have connected.
    Devices,
}

#[derive(Subcommand)]
enum KeyAction {
    /// Print the current key.
    Show,
    /// Replace the key with a fresh one. Every device has to be given the new
    /// key before it can sync again.
    Rotate,
}

fn main() {
    env_logger::Builder::new()
        .filter_level(log::LevelFilter::Info)
        .parse_default_env()
        .format_timestamp_millis()
        .init();

    let cli = Cli::parse();
    let listen: SocketAddr = match cli.listen.parse() {
        Ok(addr) => addr,
        Err(e) => {
            eprintln!("invalid --listen {:?}: {e}", cli.listen);
            std::process::exit(2);
        }
    };

    let key = match load_key(&cli) {
        Ok(key) => key,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };

    let mut config = Config::new(cli.data_dir.clone(), listen, key);
    config.log_retention = Duration::from_secs(cli.log_days * 24 * 3600);
    config.tombstone_retention = Duration::from_secs(cli.tombstone_days * 24 * 3600);
    if let Some(max) = cli.max_entry_bytes {
        config.limits.max_entry_bytes = max;
    }
    if let Some(max) = cli.max_blob_bytes {
        config.limits.max_blob_bytes = max;
    }

    match cli.command {
        Some(Command::Key { action }) => {
            let outcome = match action {
                KeyAction::Show => show_key(&config),
                KeyAction::Rotate => rotate_key(&config),
            };
            if let Err(e) = outcome {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        Some(Command::Devices) => {
            if let Err(e) = list_devices(&config) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        None => {
            if let Err(e) = serve(config) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
}

fn key_path(config: &Config) -> PathBuf {
    config.data_dir.join("key")
}

/// The key from the file, or from the environment, or a freshly generated one
/// that is written to disk (owner-only on Unix) because only its hash is kept
/// in the database.
fn load_key(cli: &Cli) -> Result<String, String> {
    if let Some(path) = &cli.key_file {
        return std::fs::read_to_string(path)
            .map(|s| s.trim().to_string())
            .map_err(|e| format!("read key file {path:?}: {e}"));
    }
    std::fs::create_dir_all(&cli.data_dir)
        .map_err(|e| format!("create {:?}: {e}", cli.data_dir))?;
    let path = cli.data_dir.join("key");
    if path.is_file() {
        return std::fs::read_to_string(&path)
            .map(|s| s.trim().to_string())
            .map_err(|e| format!("read {path:?}: {e}"));
    }
    if let Ok(from_env) = std::env::var("CLIPNOTE_SERVER_KEY") {
        let from_env = from_env.trim().to_string();
        if !from_env.is_empty() {
            write_key(&path, &from_env)?;
            return Ok(from_env);
        }
    }
    let generated = generate_key();
    write_key(&path, &generated)?;
    println!("Generated a new access key. Give it to every device:");
    println!("{generated}");
    Ok(generated)
}

fn write_key(path: &std::path::Path, key: &str) -> Result<(), String> {
    std::fs::write(path, format!("{key}\n")).map_err(|e| format!("write {path:?}: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn generate_key() -> String {
    use sha2::{Digest, Sha256};
    let mut seed = [0u8; 32];
    // Randomness comes from the OS; the hash spreads it uniformly in base64.
    if std::fs::File::open("/dev/urandom")
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut seed))
        .is_err()
    {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        seed[..16].copy_from_slice(&now.to_le_bytes());
        seed[16..].copy_from_slice(&uuid::Uuid::new_v4().as_u128().to_le_bytes());
    }
    let digest = Sha256::digest(seed);
    base64url(&digest)
}

fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[((n >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[(n & 63) as usize] as char);
        }
    }
    out
}

fn open_db(config: &Config) -> Result<rusqlite::Connection, String> {
    let conn = rusqlite::Connection::open(config.db_path())
        .map_err(|e| format!("open {:?}: {e}", config.db_path()))?;
    // The server process is not running here, so it is safe to create what is
    // missing for the subcommands.
    Ok(conn)
}

fn show_key(config: &Config) -> Result<(), String> {
    let path = key_path(config);
    let key = std::fs::read_to_string(&path).map_err(|e| format!("read {path:?}: {e}"))?;
    println!("{}", key.trim());
    Ok(())
}

fn rotate_key(config: &Config) -> Result<(), String> {
    let path = key_path(config);
    let key = generate_key();
    write_key(&path, &key)?;
    println!("New access key. Every device has to be given it:");
    println!("{key}");
    // Stop the old key hash from authenticating anything in this data set.
    let conn = open_db(config)?;
    let _ = conn.execute("DELETE FROM meta WHERE key = 'key_hash'", []);
    Ok(())
}

fn list_devices(config: &Config) -> Result<(), String> {
    let conn = open_db(config)?;
    let mut stmt = conn
        .prepare("SELECT device_id, name, app_version, last_seen_at, cursor_seq FROM devices ORDER BY last_seen_at DESC")
        .map_err(|e| format!("read devices: {e}"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, Option<i64>>(4)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    println!("{:<38} {:<20} {:<10} {:>14} {:>10}", "device id", "name", "version", "last seen (ms)", "cursor");
    for row in rows {
        let (id, name, version, last_seen, cursor) = row.map_err(|e| e.to_string())?;
        println!(
            "{:<38} {:<20} {:<10} {:>14} {:>10}",
            id,
            name,
            version,
            last_seen,
            cursor.map(|c| c.to_string()).unwrap_or_else(|| "-".into())
        );
    }
    Ok(())
}

fn serve(config: Config) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("start runtime: {e}"))?;
    runtime.block_on(async move {
        let server = Server::open(config)?;
        let listener = tokio::net::TcpListener::bind(server.config().listen)
            .await
            .map_err(|e| format!("bind {}: {e}", server.config().listen))?;
        println!("clipnote-server {} listening on {}", server.version(), server.config().listen);
        println!("data directory: {:?}", server.config().data_dir);
        tokio::select! {
            result = server.serve(listener) => result,
            _ = tokio::signal::ctrl_c() => {
                println!("shutting down");
                Ok(())
            }
        }
    })
}
