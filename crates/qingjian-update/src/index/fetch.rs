use std::time::Duration;

use serde::Deserialize;

use super::{Asset, Index, Release, SCHEMA_VERSION, signature};
use crate::UpdateError;

/// 自用 Fork 的 GitHub Releases 最新版本 API；显式设置 `QINGJIAN_UPDATE_INDEX` 时改走签名索引路径（便于测试）。
const GITHUB_LATEST_URL: &str = "https://api.github.com/repos/hspmanbu/hspinput/releases/latest";

const MAX_INDEX_BYTES: usize = 2 * 1024 * 1024;

const TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// 检查更新：默认读自用仓库 GitHub Releases；显式指定 `QINGJIAN_UPDATE_INDEX` 时走签名索引。
pub(crate) fn fetch_index(current_version: &str) -> Result<Index, UpdateError> {
    let custom = std::env::var("QINGJIAN_UPDATE_INDEX").ok();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let client = qingjian_download::client_builder()
            .timeout(TIMEOUT)
            .user_agent(format!("hspinput/{current_version}"))
            .build()?;
        if let Some(url) = custom {
            let index = download(&client, &url).await?;
            let signature_bytes = download(&client, &format!("{url}.sig")).await?;
            let signature_text =
                String::from_utf8(signature_bytes).map_err(|_| UpdateError::MalformedSignature)?;
            signature::verify(&index, &signature_text)?;
            return Index::parse(&index);
        }
        let raw = download(&client, GITHUB_LATEST_URL).await?;
        parse_github_release(&raw)
    })
}

fn parse_github_release(bytes: &[u8]) -> Result<Index, UpdateError> {
    let gh: GhRelease = serde_json::from_slice(bytes)?;
    let version = gh
        .tag_name
        .trim()
        .trim_start_matches("self-v")
        .trim_start_matches('v')
        .to_owned();
    let date = gh.published_at.split('T').next().unwrap_or("").to_owned();
    let notes: Vec<String> = gh
        .body
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(8)
        .map(str::to_owned)
        .collect();
    let mut assets = Vec::new();
    for a in gh.assets {
        let lower = a.name.to_ascii_lowercase();
        if lower.ends_with(".exe") && lower.contains("windows") {
            assets.push(Asset {
                platform: "windows".to_owned(),
                cpu: "x86_64".to_owned(),
                url: a.browser_download_url,
                mirror_urls: Vec::new(),
                file: a.name,
                size: a.size,
                sha256: String::new(),
            });
        } else if lower.ends_with(".apk") {
            assets.push(Asset {
                platform: "android".to_owned(),
                cpu: "arm64".to_owned(),
                url: a.browser_download_url,
                mirror_urls: Vec::new(),
                file: a.name,
                size: a.size,
                sha256: String::new(),
            });
        }
    }
    Ok(Index {
        schema_version: SCHEMA_VERSION,
        releases: vec![Release {
            version,
            date,
            channel: if gh.prerelease { "beta" } else { "stable" }.to_owned(),
            notes,
            mirrors: Vec::new(),
            assets,
        }],
    })
}

async fn download(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, UpdateError> {
    let response = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?;
    let bytes = response.bytes().await?;
    if bytes.len() > MAX_INDEX_BYTES {
        return Err(UpdateError::TooLarge(MAX_INDEX_BYTES));
    }
    Ok(bytes.to_vec())
}
