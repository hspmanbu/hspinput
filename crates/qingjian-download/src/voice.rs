//! 离线语音多模型预设目录与下载器：
//! 优先拉取 `<repo>/catalog.json` 获取服务端提供的全部预设组合与 SHA-256 校验值；
//! 若服务端为旧版仅提供 `manifest.json`，则自动兼容回退为 SenseVoiceSmall + Silero VAD 组合。

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MODEL_FILE: &str = "model.int8.onnx";
pub const TOKENS_FILE: &str = "tokens.txt";
pub const VAD_FILE: &str = "silero_vad.onnx";
pub const REQUIRED_FILES: [&str; 3] = [MODEL_FILE, TOKENS_FILE, VAD_FILE];
pub const DEFAULT_PRESET_ID: &str = "paraformer-bilingual-punct";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoicePresetFile {
    pub role: String,
    pub remote: String,
    pub local: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoicePreset {
    pub id: String,
    pub name: String,
    /// `sensevoice_vad` | `online_transducer` | `online_paraformer`
    pub kind: String,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub files: Vec<VoicePresetFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceCatalog {
    #[serde(default)]
    pub schema: u32,
    #[serde(default = "default_preset_id")]
    pub default_preset: String,
    #[serde(default)]
    pub presets: Vec<VoicePreset>,
}

fn default_preset_id() -> String {
    DEFAULT_PRESET_ID.to_owned()
}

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

fn pf(role: &str, remote: &str, local: &str, size: u64) -> VoicePresetFile {
    VoicePresetFile {
        role: role.to_owned(),
        remote: remote.to_owned(),
        local: local.to_owned(),
        size,
        sha256: String::new(),
    }
}

/// 内置 4 套离线语音预设目录（未联网刷新或离线环境下也可直接展示与校验）。
pub fn default_catalog() -> VoiceCatalog {
    let punct = pf(
        "punct",
        "punct/model.int8.onnx",
        "punct/model.int8.onnx",
        75_519_198,
    );
    VoiceCatalog {
        schema: 2,
        default_preset: DEFAULT_PRESET_ID.to_owned(),
        presets: vec![
            VoicePreset {
                id: "paraformer-bilingual-punct".to_owned(),
                name: "Paraformer 中英双语真流式 + 标点".to_owned(),
                kind: "online_paraformer".to_owned(),
                tag: "真流式 · 综合准确率最高（推荐）".to_owned(),
                description: "流式 Paraformer 中英双语模型，实测准确率最高，共享 CT-Transformer 标点（仅下载一次）"
                    .to_owned(),
                total_bytes: 312_720_000,
                files: vec![
                    pf(
                        "encoder",
                        "paraformer-bilingual/encoder.int8.onnx",
                        "paraformer-bilingual/encoder.int8.onnx",
                        165_460_000,
                    ),
                    pf(
                        "decoder",
                        "paraformer-bilingual/decoder.int8.onnx",
                        "paraformer-bilingual/decoder.int8.onnx",
                        71_660_000,
                    ),
                    pf(
                        "tokens",
                        "paraformer-bilingual/tokens.txt",
                        "paraformer-bilingual/tokens.txt",
                        75_756,
                    ),
                    punct.clone(),
                ],
            },
            VoicePreset {
                id: "zipformer-zh-2025-punct".to_owned(),
                name: "Zipformer 中文真流式 (2025) + 标点".to_owned(),
                kind: "online_transducer".to_owned(),
                tag: "真流式 · 支持热词 · 纯中文极快".to_owned(),
                description: "2025 版中文真流式 Zipformer，支持解码期热词偏置，共享 CT-Transformer 标点"
                    .to_owned(),
                total_bytes: 242_850_000,
                files: vec![
                    pf(
                        "encoder",
                        "zipformer-zh-2025/encoder.int8.onnx",
                        "zipformer-zh-2025/encoder.int8.onnx",
                        161_141_793,
                    ),
                    pf(
                        "decoder",
                        "zipformer-zh-2025/decoder.onnx",
                        "zipformer-zh-2025/decoder.onnx",
                        5_165_083,
                    ),
                    pf(
                        "joiner",
                        "zipformer-zh-2025/joiner.int8.onnx",
                        "zipformer-zh-2025/joiner.int8.onnx",
                        1_033_416,
                    ),
                    pf(
                        "tokens",
                        "zipformer-zh-2025/tokens.txt",
                        "zipformer-zh-2025/tokens.txt",
                        20_628,
                    ),
                    punct.clone(),
                ],
            },
            VoicePreset {
                id: "zipformer-bilingual-punct".to_owned(),
                name: "Zipformer 中英双语真流式 + 标点".to_owned(),
                kind: "online_transducer".to_owned(),
                tag: "真流式 · 支持热词 · 中英混说".to_owned(),
                description: "中英双语真流式 Zipformer，支持解码期热词偏置，共享 CT-Transformer 标点"
                    .to_owned(),
                total_bytes: 273_790_000,
                files: vec![
                    pf(
                        "encoder",
                        "zipformer-bilingual/encoder.int8.onnx",
                        "zipformer-bilingual/encoder.int8.onnx",
                        181_895_032,
                    ),
                    pf(
                        "decoder",
                        "zipformer-bilingual/decoder.int8.onnx",
                        "zipformer-bilingual/decoder.int8.onnx",
                        13_091_040,
                    ),
                    pf(
                        "joiner",
                        "zipformer-bilingual/joiner.int8.onnx",
                        "zipformer-bilingual/joiner.int8.onnx",
                        3_228_404,
                    ),
                    pf(
                        "tokens",
                        "zipformer-bilingual/tokens.txt",
                        "zipformer-bilingual/tokens.txt",
                        56_317,
                    ),
                    punct,
                ],
            },
            VoicePreset {
                id: "sensevoice-vad".to_owned(),
                name: "SenseVoiceSmall + Silero VAD".to_owned(),
                kind: "sensevoice_vad".to_owned(),
                tag: "整句精解 · 自带标点".to_owned(),
                description: "说话中滑动预览、结束时对整句完整解码，自带标点与数字规范化（ITN）"
                    .to_owned(),
                total_bytes: 240_193_589,
                files: vec![
                    pf(
                        "model",
                        "model.int8.onnx",
                        "sensevoice/model.int8.onnx",
                        239_233_841,
                    ),
                    pf("tokens", "tokens.txt", "sensevoice/tokens.txt", 315_894),
                    pf(
                        "vad",
                        "silero_vad.onnx",
                        "sensevoice/silero_vad.onnx",
                        643_854,
                    ),
                ],
            },
        ],
    }
}

/// 按 ID 查找预设；未找到时回退到第一个默认预设。
pub fn find_preset<'a>(catalog: &'a VoiceCatalog, id: &str) -> Option<&'a VoicePreset> {
    catalog
        .presets
        .iter()
        .find(|p| p.id == id)
        .or_else(|| catalog.presets.first())
}

/// 检查旧版单目录（`models/sensevoice`）是否已集齐 3 个文件。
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

/// 计算未安装预设实际仍需下载的字节数与可复用的共享标点字节数 `(need_bytes, reused_punct_bytes)`。
pub fn preset_download_plan(models_root: &Path, preset: &VoicePreset) -> (u64, u64) {
    let mut need = 0_u64;
    let mut reused_punct = 0_u64;
    for f in &preset.files {
        let p = models_root.join(&f.local);
        let ready = std::fs::metadata(&p)
            .ok()
            .filter(|m| m.is_file() && m.len() > 0 && (f.size == 0 || m.len() == f.size));
        if let Some(meta) = ready {
            if f.role == "punct" {
                reused_punct += meta.len();
            }
        } else {
            need += f.size;
        }
    }
    (need, reused_punct)
}

/// 检查指定预设在 `models_root` 下是否已全部安装，返回 `(已安装, 本地文件总字节数)`。
pub fn preset_installed_summary(models_root: &Path, preset: &VoicePreset) -> (bool, u64) {
    if preset.files.is_empty() {
        return (false, 0);
    }
    let mut all = true;
    let mut total = 0_u64;
    for f in &preset.files {
        let p = models_root.join(&f.local);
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

/// 删除旧版模型目录。
pub fn remove_models(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| format!("删除模型目录失败：{e}"))?;
    }
    Ok(())
}

/// 删除指定预设的本地模型文件；若某文件（如共享 `punct/model.int8.onnx`）仍被其他已安装预设引用则保留。
pub fn remove_preset(
    models_root: &Path,
    preset: &VoicePreset,
    all_presets: &[VoicePreset],
) -> Result<(), String> {
    let mut still_needed: HashSet<&str> = HashSet::new();
    for other in all_presets {
        if other.id == preset.id {
            continue;
        }
        if preset_installed_summary(models_root, other).0 {
            for f in &other.files {
                still_needed.insert(f.local.as_str());
            }
        }
    }
    for f in &preset.files {
        if still_needed.contains(f.local.as_str()) {
            continue;
        }
        let path = models_root.join(&f.local);
        if path.is_file() {
            std::fs::remove_file(&path).map_err(|e| format!("删除 {} 失败：{e}", f.local))?;
        }
    }
    Ok(())
}

/// 从自建仓库拉取 `<repo>/catalog.json`；若服务端无 `catalog.json` 则回退内置清单（并验证口令）。
pub fn fetch_catalog(repo_url: &str, token: Option<&str>) -> Result<VoiceCatalog, String> {
    let base = validate_repo_url(repo_url)?;
    let clean_token = token.map(str::trim).filter(|s| !s.is_empty());
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("初始化运行时失败：{e}"))?;
    rt.block_on(async move {
        let client = crate::http::client_builder()
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| format!("初始化 HTTP 客户端失败：{e}"))?;
        fetch_catalog_async(&client, base, clean_token).await
    })
}

/// 下载并校验指定预设组合到 `models_root`（自动跳过已存在且 SHA-256 匹配的共享文件，如标点模型）。
pub fn download_preset(
    repo_url: &str,
    token: Option<&str>,
    models_root: &Path,
    preset_id: &str,
    mut on_progress: impl FnMut(&str),
) -> Result<VoiceCatalog, String> {
    let base = validate_repo_url(repo_url)?;
    let clean_token = token.map(str::trim).filter(|s| !s.is_empty());
    std::fs::create_dir_all(models_root).map_err(|e| format!("创建模型目录失败：{e}"))?;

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
        let catalog = fetch_catalog_async(&client, base, clean_token).await?;
        let preset = catalog
            .presets
            .iter()
            .find(|p| p.id == preset_id)
            .cloned()
            .ok_or_else(|| format!("服务端未提供预设：{preset_id}"))?;

        let total_files = preset.files.len();
        for (idx, file) in preset.files.iter().enumerate() {
            let dest = models_root.join(&file.local);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("创建目录失败（{}）：{e}", parent.display()))?;
            }
            let size_ok = file.size == 0
                || std::fs::metadata(&dest).is_ok_and(|m| m.is_file() && m.len() == file.size);
            let already_valid = dest.is_file()
                && std::fs::metadata(&dest).is_ok_and(|m| m.len() > 0)
                && size_ok
                && (file.sha256.is_empty()
                    || sha256_file(&dest).is_ok_and(|h| h.eq_ignore_ascii_case(&file.sha256)));
            if already_valid {
                let tag = if file.role == "punct" {
                    "已复用本地共享标点"
                } else {
                    "已就绪（校验通过）"
                };
                on_progress(&format!(
                    "[{}/{}] {} {tag}",
                    idx + 1,
                    total_files,
                    file.remote
                ));
                continue;
            }
            on_progress(&format!(
                "[{}/{}] 正在下载 {} …",
                idx + 1,
                total_files,
                file.remote
            ));
            let url = format!("{base}/{}", file.remote.trim_start_matches('/'));
            let tmp = dest.with_extension("tmp");
            download_one(
                &client,
                &url,
                clean_token,
                &tmp,
                &dest,
                &file.sha256,
                |pct| {
                    on_progress(&format!(
                        "[{}/{}] 正在下载 {}（{}%）",
                        idx + 1,
                        total_files,
                        file.remote,
                        pct
                    ));
                },
            )
            .await?;
        }
        Ok(catalog)
    })
}

/// 兼容旧版入口：下载默认 `sensevoice-vad` 组合到 `dest_dir`（指向 `models/sensevoice`）。
pub fn download_sensevoice_models(
    repo_url: &str,
    token: Option<&str>,
    dest_dir: &Path,
    on_progress: impl FnMut(&str),
) -> Result<(), String> {
    let models_root = dest_dir.parent().unwrap_or(dest_dir);
    download_preset(repo_url, token, models_root, DEFAULT_PRESET_ID, on_progress).map(|_| ())
}

fn validate_repo_url(repo_url: &str) -> Result<&str, String> {
    let base = repo_url.trim().trim_end_matches('/');
    if !base.starts_with("http://") && !base.starts_with("https://") {
        return Err("模型仓库地址必须以 http:// 或 https:// 开头".to_owned());
    }
    Ok(base)
}

fn attach_token(req: reqwest::RequestBuilder, token: Option<&str>) -> reqwest::RequestBuilder {
    match token {
        Some(t) => req
            .header("Authorization", format!("Bearer {t}"))
            .header("X-Access-Token", t),
        None => req,
    }
}

async fn fetch_catalog_async(
    client: &reqwest::Client,
    base: &str,
    token: Option<&str>,
) -> Result<VoiceCatalog, String> {
    let url = format!("{base}/catalog.json");
    let resp = attach_token(client.get(&url).timeout(Duration::from_secs(12)), token)
        .send()
        .await
        .map_err(|e| format!("无法连接模型仓库（{url}）：{e}"))?;
    if resp.status().as_u16() == 401 || resp.status().as_u16() == 403 {
        return Err("下载口令错误或未填写（HTTP 401）".to_owned());
    }
    if resp.status().is_success() {
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("读取模型清单失败：{e}"))?;
        let parsed: VoiceCatalog =
            serde_json::from_slice(&bytes).map_err(|e| format!("解析 catalog.json 失败：{e}"))?;
        if !parsed.presets.is_empty() {
            return Ok(parsed);
        }
    }
    // 兼容旧版仅提供 manifest.json 的服务端
    let manifest = fetch_manifest(client, base, token).await?;
    let mut fallback = default_catalog();
    if let Some(sv) = fallback.presets.first_mut() {
        for f in &mut sv.files {
            if let Some(meta) = manifest.get(&f.remote) {
                if meta.size > 0 {
                    f.size = meta.size;
                }
                if !meta.sha256.is_empty() {
                    f.sha256 = meta.sha256.clone();
                }
            }
        }
        sv.total_bytes = sv.files.iter().map(|f| f.size).sum();
    }
    Ok(fallback)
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
