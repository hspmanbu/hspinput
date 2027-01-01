//! 跨端加密 WebDAV 同步：支持 HTTP（非局域网会向界面返回警告）、独立同步密码端到端加密、
//! 通用配置子集互通、输入习惯 / 自定义短语 / 屏蔽词 / 中文释义 / 用户及下载词库以及可选云密钥同步。

pub mod crypto;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Method;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::http::client_builder;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Error)]
pub enum WebdavError {
    #[error("WebDAV URL is empty or invalid")]
    InvalidUrl,
    #[error("sync password is required for encryption")]
    MissingSyncPassword,
    #[error("wrong sync password or corrupted remote file")]
    WrongPasswordOrCorrupt,
    #[error("crypto error: {0}")]
    Crypto(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("server returned HTTP {0}")]
    Status(u16),
    #[error("io error: {0}")]
    Io(String),
}

/// 同步连接与内容开关。密码与同步密码仅从本机安全存储读取，绝不写入共享配置。
#[derive(Debug, Clone)]
pub struct WebdavConfig {
    pub url: String,
    pub username: String,
    pub password: String,
    pub sync_password: String,
    pub folder: String,
    pub sync_config: bool,
    pub sync_habits: bool,
    pub sync_phrases: bool,
    pub sync_dicts: bool,
    pub sync_api_keys: bool,
}

/// 本机各同步数据文件路径。
#[derive(Debug, Clone, Default)]
pub struct WebdavPaths {
    pub config_shared: Option<PathBuf>,
    pub habits_archive: Option<PathBuf>,
    pub voice_corrections_tsv: Option<PathBuf>,
    pub phrases_tsv: Option<PathBuf>,
    pub blocked_tsv: Option<PathBuf>,
    pub chinese_gloss_tsv: Option<PathBuf>,
    pub user_dicts_dir: Option<PathBuf>,
    pub downloaded_dicts_dir: Option<PathBuf>,
    pub secrets_json: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ManifestEntry {
    pub sha256: String,
    pub updated_at: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncManifest {
    pub version: u32,
    pub updated_at: u64,
    pub entries: BTreeMap<String, ManifestEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncReport {
    pub ok: bool,
    pub uploaded: usize,
    pub downloaded: usize,
    pub skipped: usize,
    pub warnings: Vec<String>,
    pub logs: Vec<String>,
    pub finished_at: u64,
}

/// 判断 URL 是否为非局域网明文 HTTP（界面据此给出安全提示，但不阻止用户连接）。
pub fn is_non_lan_http(url: &str) -> bool {
    let trimmed = url.trim().to_ascii_lowercase();
    let Some(rest) = trimmed.strip_prefix("http://") else {
        return false;
    };
    let host_port = rest.split('/').next().unwrap_or("");
    let host = host_port
        .rsplit('@')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    if host == "localhost" || host == "127.0.0.1" || host == "::1" || host.ends_with(".local") {
        return false;
    }
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        let oct = ip.octets();
        let lan = oct[0] == 10
            || oct[0] == 127
            || (oct[0] == 172 && (16..=31).contains(&oct[1]))
            || (oct[0] == 192 && oct[1] == 168)
            || (oct[0] == 169 && oct[1] == 254);
        return !lan;
    }
    true
}

/// 从同步日志中脱敏密码与密钥。
pub fn sanitize_log(message: &str, secrets: &[&str]) -> String {
    let mut out = message.to_owned();
    for secret in secrets {
        if secret.len() >= 4 {
            out = out.replace(secret, "***");
        }
    }
    out
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn file_mtime_secs(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn normalize_base(url: &str, folder: &str) -> Result<String, WebdavError> {
    let base = url.trim().trim_end_matches('/');
    if base.is_empty() || (!base.starts_with("http://") && !base.starts_with("https://")) {
        return Err(WebdavError::InvalidUrl);
    }
    let clean_folder = folder.trim().trim_matches('/');
    if clean_folder.is_empty() {
        Ok(format!("{base}/hspinput"))
    } else {
        Ok(format!("{base}/{clean_folder}"))
    }
}

/// 执行一次完整的双向加密 WebDAV 同步（同步阻塞入口，供后台线程或 JNI 调用）。
pub fn sync_now(cfg: &WebdavConfig, paths: &WebdavPaths) -> Result<SyncReport, WebdavError> {
    if cfg.sync_password.is_empty() {
        return Err(WebdavError::MissingSyncPassword);
    }
    let root = normalize_base(&cfg.url, &cfg.folder)?;
    let secrets = [cfg.password.as_str(), cfg.sync_password.as_str()];
    let mut report = SyncReport::default();
    if is_non_lan_http(&cfg.url) {
        report
            .warnings
            .push("当前使用非局域网 HTTP 传输，请确保已启用独立同步密码加密".to_owned());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| WebdavError::Network(e.to_string()))?;
    let client = client_builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        .user_agent(format!("hspinput/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| WebdavError::Network(e.to_string()))?;

    let result = runtime.block_on(run_sync(&client, &root, cfg, paths, &mut report));
    report.finished_at = now_secs();
    match result {
        Ok(()) => {
            report.ok = true;
            report.logs.push(format!(
                "同步完成：上传 {} 项，下载 {} 项，跳过 {} 项",
                report.uploaded, report.downloaded, report.skipped
            ));
            Ok(report)
        }
        Err(err) => {
            let clean = sanitize_log(&err.to_string(), &secrets);
            report.ok = false;
            report.logs.push(format!("同步失败：{clean}"));
            Err(match err {
                WebdavError::Network(_) => WebdavError::Network(clean),
                WebdavError::Crypto(_) => WebdavError::Crypto(clean),
                WebdavError::Io(_) => WebdavError::Io(clean),
                other => other,
            })
        }
    }
}

async fn mkcol(client: &reqwest::Client, cfg: &WebdavConfig, url: &str) -> Result<(), WebdavError> {
    let method = Method::from_bytes(b"MKCOL").expect("valid MKCOL");
    let mut req = client.request(method, url);
    if !cfg.username.is_empty() {
        req = req.basic_auth(&cfg.username, Some(&cfg.password));
    }
    let resp = req
        .send()
        .await
        .map_err(|e| WebdavError::Network(e.to_string()))?;
    let code = resp.status().as_u16();
    // 201 创建成功，405/301/200 已存在
    if (200..300).contains(&code) || code == 405 || code == 301 || code == 302 {
        Ok(())
    } else if code == 401 || code == 403 {
        Err(WebdavError::Status(code))
    } else {
        Ok(())
    }
}

async fn get_file(
    client: &reqwest::Client,
    cfg: &WebdavConfig,
    url: &str,
) -> Result<Option<Vec<u8>>, WebdavError> {
    let mut req = client.get(url);
    if !cfg.username.is_empty() {
        req = req.basic_auth(&cfg.username, Some(&cfg.password));
    }
    let resp = req
        .send()
        .await
        .map_err(|e| WebdavError::Network(e.to_string()))?;
    let code = resp.status().as_u16();
    if code == 404 {
        return Ok(None);
    }
    if !(200..300).contains(&code) {
        return Err(WebdavError::Status(code));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| WebdavError::Network(e.to_string()))?;
    Ok(Some(bytes.to_vec()))
}

async fn put_file(
    client: &reqwest::Client,
    cfg: &WebdavConfig,
    url: &str,
    data: Vec<u8>,
) -> Result<(), WebdavError> {
    let mut req = client.put(url).body(data);
    if !cfg.username.is_empty() {
        req = req.basic_auth(&cfg.username, Some(&cfg.password));
    }
    let resp = req
        .send()
        .await
        .map_err(|e| WebdavError::Network(e.to_string()))?;
    let code = resp.status().as_u16();
    if (200..300).contains(&code) {
        Ok(())
    } else {
        Err(WebdavError::Status(code))
    }
}

async fn run_sync(
    client: &reqwest::Client,
    root: &str,
    cfg: &WebdavConfig,
    paths: &WebdavPaths,
    report: &mut SyncReport,
) -> Result<(), WebdavError> {
    mkcol(client, cfg, root).await?;
    let manifest_url = format!("{root}/manifest.json.enc");
    let mut manifest = match get_file(client, cfg, &manifest_url).await? {
        Some(blob) => {
            let plain = crypto::decrypt(&blob, &cfg.sync_password)?;
            serde_json::from_slice::<SyncManifest>(&plain)
                .map_err(|e| WebdavError::Crypto(format!("bad manifest: {e}")))?
        }
        None => SyncManifest {
            version: 1,
            updated_at: 0,
            entries: BTreeMap::new(),
        },
    };

    let mut targets: Vec<(&str, PathBuf)> = Vec::new();
    if cfg.sync_config
        && let Some(p) = &paths.config_shared
    {
        targets.push(("config-shared.toml.enc", p.clone()));
    }
    if cfg.sync_habits {
        if let Some(p) = &paths.habits_archive {
            targets.push(("habits.qjz.enc", p.clone()));
        }
        if let Some(p) = &paths.voice_corrections_tsv {
            targets.push(("voice-corrections.tsv.enc", p.clone()));
        }
    }
    if cfg.sync_phrases {
        if let Some(p) = &paths.phrases_tsv {
            targets.push(("phrases.tsv.enc", p.clone()));
        }
        if let Some(p) = &paths.blocked_tsv {
            targets.push(("blocked.tsv.enc", p.clone()));
        }
        if let Some(p) = &paths.chinese_gloss_tsv {
            targets.push(("chinese-gloss.tsv.enc", p.clone()));
        }
    }
    if cfg.sync_api_keys
        && let Some(p) = &paths.secrets_json
    {
        targets.push(("secrets.json.enc", p.clone()));
    }

    for (remote_name, local_path) in targets {
        sync_one_file(
            client,
            cfg,
            root,
            remote_name,
            &local_path,
            &mut manifest,
            report,
        )
        .await?;
    }

    if cfg.sync_dicts {
        mkcol(client, cfg, &format!("{root}/dicts")).await?;
        let mut dict_files: BTreeMap<String, PathBuf> = BTreeMap::new();
        for dir in [&paths.user_dicts_dir, &paths.downloaded_dicts_dir]
            .into_iter()
            .flatten()
        {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                    if path.is_file()
                        && matches!(ext, "qj" | "qjz")
                        && let Some(name) = path.file_name().and_then(|n| n.to_str())
                    {
                        dict_files.insert(format!("dicts/{name}.enc"), path);
                    }
                }
            }
        }
        // 拉取远端存在但本地缺失的词库
        let remote_dicts: Vec<String> = manifest
            .entries
            .keys()
            .filter(|k| k.starts_with("dicts/"))
            .cloned()
            .collect();
        for key in remote_dicts {
            if !dict_files.contains_key(&key)
                && let Some(base_dir) = paths
                    .downloaded_dicts_dir
                    .as_ref()
                    .or(paths.user_dicts_dir.as_ref())
            {
                let file_name = key.trim_start_matches("dicts/").trim_end_matches(".enc");
                if crate::is_safe_name(file_name) {
                    let dest = base_dir.join(file_name);
                    dict_files.insert(key, dest);
                }
            }
        }
        for (key, local_path) in dict_files {
            sync_one_file(client, cfg, root, &key, &local_path, &mut manifest, report).await?;
        }
    }

    manifest.updated_at = now_secs();
    let encoded_manifest =
        serde_json::to_vec(&manifest).map_err(|e| WebdavError::Crypto(e.to_string()))?;
    let encrypted = crypto::encrypt(&encoded_manifest, &cfg.sync_password)?;
    put_file(client, cfg, &manifest_url, encrypted).await?;
    Ok(())
}

async fn sync_one_file(
    client: &reqwest::Client,
    cfg: &WebdavConfig,
    root: &str,
    remote_key: &str,
    local_path: &Path,
    manifest: &mut SyncManifest,
    report: &mut SyncReport,
) -> Result<(), WebdavError> {
    let url = format!("{root}/{remote_key}");
    let local_bytes = std::fs::read(local_path).ok();
    let local_mtime = file_mtime_secs(local_path);
    let local_state = local_bytes.map(|bytes| {
        let hash = sha256_hex(&bytes);
        (bytes, hash)
    });
    let remote_meta = manifest.entries.get(remote_key).cloned();

    match (local_state, remote_meta) {
        (Some((bytes, hash)), None) => {
            let encrypted = crypto::encrypt(&bytes, &cfg.sync_password)?;
            put_file(client, cfg, &url, encrypted).await?;
            manifest.entries.insert(
                remote_key.to_owned(),
                ManifestEntry {
                    sha256: hash,
                    updated_at: local_mtime.max(now_secs()),
                    bytes: bytes.len() as u64,
                },
            );
            report.uploaded += 1;
            report.logs.push(format!("↑ 上传 {remote_key}"));
        }
        (Some((_, hash)), Some(meta)) if hash == meta.sha256 => {
            report.skipped += 1;
        }
        (Some((bytes, hash)), Some(meta)) if local_mtime >= meta.updated_at => {
            let encrypted = crypto::encrypt(&bytes, &cfg.sync_password)?;
            put_file(client, cfg, &url, encrypted).await?;
            manifest.entries.insert(
                remote_key.to_owned(),
                ManifestEntry {
                    sha256: hash,
                    updated_at: local_mtime.max(now_secs()),
                    bytes: bytes.len() as u64,
                },
            );
            report.uploaded += 1;
            report.logs.push(format!("↑ 更新 {remote_key}"));
        }
        (_, Some(_)) => {
            if let Some(blob) = get_file(client, cfg, &url).await? {
                let plain = crypto::decrypt(&blob, &cfg.sync_password)?;
                if let Some(parent) = local_path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| WebdavError::Io(e.to_string()))?;
                }
                let tmp = local_path.with_extension("davtmp");
                std::fs::write(&tmp, &plain).map_err(|e| WebdavError::Io(e.to_string()))?;
                std::fs::rename(&tmp, local_path).map_err(|e| WebdavError::Io(e.to_string()))?;
                report.downloaded += 1;
                report.logs.push(format!("↓ 下载 {remote_key}"));
            } else {
                report.skipped += 1;
            }
        }
        (None, None) => {
            report.skipped += 1;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_non_lan_http_correctly() {
        assert!(!is_non_lan_http("https://dav.example.com/"));
        assert!(!is_non_lan_http("http://192.168.1.10:5005/webdav"));
        assert!(!is_non_lan_http("http://10.0.0.2/dav"));
        assert!(!is_non_lan_http("http://localhost:8080/dav"));
        assert!(!is_non_lan_http("http://nas.local/dav"));
        assert!(is_non_lan_http("http://dav.example.com/webdav"));
        assert!(is_non_lan_http("http://8.8.8.8/dav"));
    }

    #[test]
    fn sanitizes_secrets_from_log_lines() {
        let out = sanitize_log("auth failed for mySecretPass", &["mySecretPass", "x"]);
        assert_eq!(out, "auth failed for ***");
    }
}
