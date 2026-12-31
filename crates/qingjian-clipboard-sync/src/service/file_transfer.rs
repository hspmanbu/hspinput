//! 按需流式文件传输：走独立 `MODE_FILE` Noise 加密连接，64 KiB 分块直写磁盘临时文件，
//! 校验字节数与 SHA-256 后原子落盘；无单文件大小上限，内存占用恒定。

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::state::Shared;
use super::{CONNECT_TIMEOUT, IO_TIMEOUT, device_id_of, lock};
use crate::channel::{accept, connect_file};
use crate::error::SyncError;
use crate::peers::hex;
use crate::sync::Replica;

/// 单块流式传输大小（64 KiB；受 Noise 单帧上限 65535 字节约束，留出 16 字节 tag 与余量）。
const CHUNK_SIZE: usize = 60 * 1024;

/// 服务端错误前缀。
const ERR_PREFIX: &[u8] = b"\0err:";

#[derive(Debug, Serialize, Deserialize)]
struct FileRequest {
    record_id: String,
    index: usize,
}

/// 发送端：接收 `{ record_id, index }` 并流式发送文件块，末尾发空帧表示 EOF。
pub(super) fn serve_file(
    stream: TcpStream,
    _address: SocketAddr,
    shared: &Shared,
) -> Result<(), SyncError> {
    let mut channel = accept(stream, &shared.identity, |key| {
        lock(&shared.book).contains(key)
    })?;
    let raw = channel.receive()?;
    let request: FileRequest = serde_json::from_slice(&raw)?;
    let path = shared.replica.file_path(&request.record_id, request.index);
    let Some(path) = path.filter(|p| p.is_file()) else {
        let _ = channel.send(&[ERR_PREFIX, b"file unavailable"].concat());
        return Err(SyncError::Protocol("requested file unavailable".to_owned()));
    };
    let mut file = match File::open(&path) {
        Ok(file) => file,
        Err(error) => {
            let mut msg = ERR_PREFIX.to_vec();
            msg.extend_from_slice(error.to_string().as_bytes());
            let _ = channel.send(&msg);
            return Err(error.into());
        }
    };
    let mut buf = vec![0_u8; CHUNK_SIZE];
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            channel.send(&[])?;
            break;
        }
        channel.send(&buf[..read])?;
    }
    Ok(())
}

/// 接收端：向已配对设备流式拉取指定文件并写入 `dest_path`（先写 `.part` 临时文件并校验 SHA-256）。
#[allow(clippy::too_many_arguments)]
pub(super) fn pull_file(
    shared: &Shared,
    peer_id: &str,
    record_id: &str,
    index: usize,
    expected_size: u64,
    expected_sha256: &str,
    dest_path: &Path,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<(), SyncError> {
    let addresses = peer_addresses(shared, peer_id)?;
    let mut last_err = None;
    let mut connected = None;
    for addr in addresses {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(stream) => {
                connected = Some(stream);
                break;
            }
            Err(error) => last_err = Some(error),
        }
    }
    let Some(stream) = connected else {
        return Err(last_err
            .map(SyncError::from)
            .unwrap_or_else(|| SyncError::Protocol("peer offline".to_owned())));
    };
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let expected_peer = peer_id.to_owned();
    let mut channel = connect_file(stream, &shared.identity, |key| {
        device_id_of(key) == expected_peer
    })?;
    let req = serde_json::to_vec(&FileRequest {
        record_id: record_id.to_owned(),
        index,
    })?;
    channel.send(&req)?;

    if let Some(parent) = dest_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp_path = dest_path.with_extension(format!(
        "{}.part",
        dest_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("bin")
    ));
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&temp_path)?;
    let mut hasher = Sha256::new();
    let mut received: u64 = 0;

    let result = (|| -> Result<(), SyncError> {
        loop {
            let chunk = channel.receive()?;
            if chunk.is_empty() {
                break;
            }
            if let Some(reason) = chunk.strip_prefix(ERR_PREFIX) {
                return Err(SyncError::Protocol(
                    String::from_utf8_lossy(reason).into_owned(),
                ));
            }
            file.write_all(&chunk)?;
            hasher.update(&chunk);
            received += chunk.len() as u64;
            on_progress(received, expected_size);
        }
        file.flush()?;
        drop(file);
        if expected_size > 0 && received != expected_size {
            return Err(SyncError::Protocol(format!(
                "file size mismatch: got {received}, expected {expected_size}"
            )));
        }
        if !expected_sha256.is_empty() {
            let actual = hex(&hasher.finalize());
            if !actual.eq_ignore_ascii_case(expected_sha256) {
                return Err(SyncError::Protocol("file sha256 mismatch".to_owned()));
            }
        }
        std::fs::rename(&temp_path, dest_path)?;
        Ok(())
    })();

    if result.is_err() {
        let _ = std::fs::remove_file(&temp_path);
    }
    result
}

fn peer_addresses(shared: &Shared, peer_id: &str) -> Result<Vec<SocketAddr>, SyncError> {
    let book = lock(&shared.book);
    let peer = book
        .peers()
        .iter()
        .find(|p| p.device_id == peer_id)
        .ok_or(SyncError::UnknownPeer)?;
    let mut addresses: Vec<SocketAddr> = peer
        .last_address
        .as_deref()
        .and_then(|s| s.parse().ok())
        .into_iter()
        .collect();
    if let Some(nearby) = lock(&shared.nearby).get(peer_id) {
        for addr in &nearby.addresses {
            if !addresses.contains(addr) {
                addresses.push(*addr);
            }
        }
    }
    if addresses.is_empty() {
        return Err(SyncError::Protocol("peer address unknown".to_owned()));
    }
    Ok(addresses)
}
