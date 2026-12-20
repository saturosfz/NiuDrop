// SPDX-License-Identifier: GPL-2.0-only
//! Native HyperConnect transport. Protocol definitions derived from HyperClix (MIT).
use super::*;
use base64::{
    engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD as URL64},
    Engine,
};
use prost::Message;
use sha2::{Digest, Sha256};
use std::{
    net::{Ipv4Addr, SocketAddrV4},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream, UdpSocket},
    sync::{mpsc, watch},
    time::{sleep, timeout},
};

#[allow(dead_code)]
mod proto {
    include!(concat!(env!("OUT_DIR"), "/hyperclix.proto.lyra.rs"));
    include!(concat!(env!("OUT_DIR"), "/hyperclix.proto.auth.rs"));
    include!(concat!(env!("OUT_DIR"), "/hyperclix.proto.features.rs"));
}
use proto::*;
// All scalar and submessage fields in Xiaomi's three schemas are proto2 optional.
// Preserve explicit zero values on the wire.
macro_rules! msg{($ty:ident,$($field:ident:$val:expr),* $(,)?)=>{ $ty{$($field:Some($val),)*..Default::default()} };}
fn ensure(cond: bool, reason: &'static str) -> Result<()> {
    if cond {
        Ok(())
    } else {
        Err(reason.into())
    }
}
fn random_id() -> u32 {
    (rand::random::<u32>() & 0x7fff_ffff).max(1)
}
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn sha(s: impl AsRef<[u8]>) -> String {
    hex::encode_upper(Sha256::digest(s))
}
fn emit(v: Value) {
    println!("{v}")
}
/// 临时诊断日志：写到安装目录 data/mi-debug.log（1 MiB 自动轮转到 .old）
pub(crate) fn dlog(msg: impl AsRef<str>) {
    use std::io::Write;
    const MAX_LOG: u64 = 1024 * 1024;
    static LOG_LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("data")))
    else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let _guard = LOG_LOCK.get_or_init(|| std::sync::Mutex::new(())).lock().unwrap_or_else(|e| e.into_inner());
    let path = dir.join("mi-debug.log");
    if std::fs::metadata(&path).map(|m| m.len() >= MAX_LOG).unwrap_or(false) {
        let old = dir.join("mi-debug.log.old");
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(&path, &old);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(f, "{} {}", now(), msg.as_ref());
    }
}
mod auth;
mod ble;
mod link;
use auth::{open, seal, Account};
use link::Link;

mod express;
mod session;

mod transfer;

mod runner;
pub use runner::run;
