// SPDX-License-Identifier: GPL-2.0-only
// Derived from NekoDrop (https://github.com/zheznanohana/nekodrop), GPL-2.0-only; adapted for NiuDrop.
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
const MAX_LOG: u64 = 1024 * 1024;

struct RotatingLog {
    path: Option<PathBuf>,
    old: Option<PathBuf>,
    file: Option<std::fs::File>,
    written: u64,
}

impl RotatingLog {
    fn new(filename: &str) -> Self {
        let dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("data")));
        let Some(dir) = dir else {
            return Self { path: None, old: None, file: None, written: 0 };
        };
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(filename);
        let old = dir.join(format!("{filename}.old"));
        let written = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let mut log = Self {
            path: Some(path),
            old: Some(old),
            file: None,
            written,
        };
        if log.written >= MAX_LOG {
            log.rotate();
        }
        log
    }

    fn rotate(&mut self) {
        self.file = None;
        let (Some(path), Some(old)) = (&self.path, &self.old) else {
            return;
        };
        let _ = std::fs::remove_file(old);
        if std::fs::rename(path, old).is_ok() {
            self.written = 0;
        } else if let Ok(f) = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(path)
        {
            // 旧日志被占用时至少截断当前文件，避免无限增长。
            self.file = Some(f);
            self.written = 0;
        }
    }

    fn write_line(&mut self, line: &str) {
        use std::io::Write;
        if self.path.is_none() {
            return;
        }
        if self.written >= MAX_LOG {
            self.rotate();
        }
        if self.file.is_none() {
            let Some(path) = &self.path else { return };
            self.file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .ok();
            if self.file.is_none() {
                return;
            }
        }
        if let Some(f) = self.file.as_mut() {
            if f.write_all(line.as_bytes()).is_ok() {
                self.written += line.len() as u64;
            } else {
                self.file = None;
            }
        }
    }
}

/// 临时诊断日志：写到安装目录 data/mi-debug.log（1 MiB 自动轮转到 .old）
pub(crate) fn dlog(msg: impl AsRef<str>) {
    static LOG: std::sync::OnceLock<std::sync::Mutex<RotatingLog>> = std::sync::OnceLock::new();
    let log = LOG.get_or_init(|| std::sync::Mutex::new(RotatingLog::new("mi-debug.log")));
    let mut log = log.lock().unwrap_or_else(|e| e.into_inner());
    log.write_line(&format!("{} {}\n", now(), msg.as_ref()));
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
