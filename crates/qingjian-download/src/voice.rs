//! 离线语音模型（SenseVoiceSmall int8 + Silero VAD）下载器：
//! 优先拉取 `<repo>/manifest.json` 获取文件清单与 SHA-256 校验值；无 manifest 时回退为 3 文件扁平下载。

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

pub const MODEL_FILE: &str = "model.int8.onnx";
pub const TOKENS_FILE: &str = "tokens.txt";
pub const VAD_FILE: &str = "silero_vad.onnx";
pub const REQUIRED_FILES: [&str; 3] = [MODEL_FILE, TOKENS_FILE, VAD_FILE];

#[derive(Debug, Deserialize)]
struct RemoteManifest {
    #[serde(default)]
    files: HashMap<String, ManifestEntry>,
}

#[derive(Debug, Deserialize)]
struct ManifestEntry {
    #[serde(default)]
    size: u64,
    #[serde(default)]
    sha256: String,
}

/// 检查模型目录是否已集齐 3 个文件，并返回 `(已安装, 总字节数)`。
pub fn installed_summary(dir: &Path) -> (bool, u64) {
    let mut all = true;
    let mut total = 0_u64;
    for name in REQUIRED_FILES {
        let p = dir.join(name);
        if let Ok(meta) = std::fs::metadata(&p)
            && meta.is_file()
            && meta.len() > 0
        {
            total += meta.len();
        } else {
            all = false;
        }
    }
    (all, total)
}

/// 删除模型目录下的全部模型文件。
pub fn remove_models(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| format!("删除模型目录失败：{e}"))?;
    }
    Ok(())
}

/// 从自定义模型仓库地址同步下载 3 个模型文件至 `dest_dir`（支持可选 Bearer Token 鉴权、SHA-256 校验与原子落盘）。
pub fn download_sensevoice_models(
    repo_url: &str,
    token: Option<&str>,
    dest_dir: &Path,
    mut on_progress: impl FnMut(&str),
) -> Result<(), String> {
    let base = repo_url.trim().trim_end_matches('/');
    if !base.starts_with("http://") && !base.starts_with("https://") {
        return Err("模型仓库地址必须以 http:// 或 https:// 开头".to_owned());
    }
    let clean_token = token.map(str::trim).filter(|s| !s.is_empty());
    std::fs::create_dir_all(dest_dir).map_err(|e| format!("创建模型目录失败：{e}"))?;

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("初始化运行时失败：{e}"))?;

    rt.block_on(async move {
        let client = crate::http::client_builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(600))
            .build()
            .map_err(|e| format!("初始化 HTTP 客户端失败：{e}"))?;

        on_progress("正在获取服务端模型清单…");
        let manifest = fetch_manifest(&client, base, clean_token).await?;

        for name in REQUIRED_FILES {
            let expected = manifest.get(name);
            let dest = dest_dir.join(name);
            if let Some(meta) = expected
                && !meta.sha256.is_empty()
                && dest.is_file()
                && (meta.size == 0 || std::fs::metadata(&dest).is_ok_and(|m| m.len() == meta.size))
                && sha256_file(&dest).is_ok_and(|h| h.eq_ignore_ascii_case(&meta.sha256))
            {
                on_progress(&format!("{name} 已是最新（SHA-256 校验通过）"));
                continue;
            }
            on_progress(&format!("正在下载 {name} …"));
            let url = format!("{base}/{name}");
            let tmp = dest_dir.join(format!("{name}.tmp"));
            let expected_hash = expected.map(|m| m.sha256.as_str()).unwrap_or("");
            download_one(
                &client,
                &url,
                clean_token,
                &tmp,
                &dest,
                expected_hash,
                |pct| {
                    on_progress(&format!("正在下载 {name}（{pct}%）"));
                },
            )
            .await?;
        }
        Ok(())
    })
}

fn attach_token(req: reqwest::RequestBuilder, token: Option<&str>) -> reqwest::RequestBuilder {
    match token {
        Some(t) => req
            .header("Authorization", format!("Bearer {t}"))
            .header("X-Access-Token", t),
        None => req,
    }
}

async fn fetch_manifest(
    client: &reqwest::Client,
    base: &str,
    token: Option<&str>,
) -> Result<HashMap<String, ManifestEntry>, String> {
    let url = format!("{base}/manifest.json");
    let Ok(resp) = attach_token(client.get(&url).timeout(Duration::from_secs(10)), token)
        .send()
        .await
    else {
        return Ok(HashMap::new());
    };
    if resp.status().as_u16() == 401 || resp.status().as_u16() == 403 {
        return Err("下载口令错误或未填写（HTTP 401）".to_owned());
    }
    if !resp.status().is_success() {
        return Ok(HashMap::new());
    }
    let Ok(bytes) = resp.bytes().await else {
        return Ok(HashMap::new());
    };
    Ok(serde_json::from_slice::<RemoteManifest>(&bytes)
        .map(|m| m.files)
        .unwrap_or_default())
}

async fn download_one(
    client: &reqwest::Client,
    url: &str,
    token: Option<&str>,
    tmp: &Path,
    dest: &Path,
    expected_sha256: &str,
    mut on_pct: impl FnMut(u8),
) -> Result<(), String> {
    let mut resp = attach_token(client.get(url), token)
        .send()
        .await
        .map_err(|e| format!("请求失败（{url}）：{e}"))?;
    if resp.status().as_u16() == 401 || resp.status().as_u16() == 403 {
        return Err("下载口令错误或未填写（HTTP 401）".to_owned());
    }
    if !resp.status().is_success() {
        return Err(format!(
            "下载失败：HTTP {}（{url}）",
            resp.status().as_u16()
        ));
    }
    let total = resp.content_length().unwrap_or(0);
    let mut file = File::create(tmp).map_err(|e| format!("创建临时文件失败：{e}"))?;
    let mut hasher = Sha256::new();
    let mut done = 0_u64;
    let mut last_pct: Option<u8> = None;

    while let Some(chunk) = resp.chunk().await.map_err(|e| {
        format!(
            "读取响应流失败（已收 {done} / 预期 {total} 字节，请检查服务端文件权限 chmod -R a+rX）：{e}"
        )
    })? {
        file.write_all(&chunk)
            .map_err(|e| format!("写入模型文件失败：{e}"))?;
        hasher.update(&chunk);
        done += chunk.len() as u64;
        if let Some(raw) = done.saturating_mul(100).checked_div(total) {
            let pct = raw.min(100) as u8;
            if last_pct != Some(pct) {
                last_pct = Some(pct);
                on_pct(pct);
            }
        }
    }
    if total > 0 && done != total {
        let _ = std::fs::remove_file(tmp);
        return Err(format!(
            "服务端提前中断传输（已收 {done} / 预期 {total} 字节，请检查服务端文件读权限 chmod -R a+rX）"
        ));
    }
    file.flush().map_err(|e| format!("刷盘失败：{e}"))?;
    drop(file);

    if !expected_sha256.is_empty() {
        let actual = hex_lower(&hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected_sha256) {
            let _ = std::fs::remove_file(tmp);
            return Err("SHA-256 校验失败（文件可能损坏）".to_owned());
        }
    }
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    std::fs::rename(tmp, dest).map_err(|e| format!("落盘模型文件失败：{e}"))?;
    Ok(())
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0_u8; 128 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_lower(&hasher.finalize()))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}
