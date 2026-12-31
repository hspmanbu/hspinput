use serde::{Deserialize, Serialize};

/// 定时同步可选档位（分钟，0 表示关闭定时仅手动/开机首次）。
pub const WEBDAV_INTERVAL_MINUTES: [u32; 8] = [0, 30, 60, 120, 240, 360, 720, 1440];

/// `[webdav]` 分节：双端通用的加密 WebDAV 同步配置（密码与同步密码不写入此文件）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebdavConfig {
    /// 是否启用 WebDAV 同步。
    pub enabled: bool,

    /// 服务器地址（支持 http:// 与 https://）。
    pub url: String,

    /// WebDAV 用户名。
    pub username: String,

    /// 远端同步根目录名（默认 `hspinput`）。
    pub folder: String,

    /// 定时同步间隔（分钟），0 关闭定时；开机首次唤出键盘仍会自动同步一次。
    pub interval_minutes: u32,

    /// 同步通用配置子集。
    pub sync_config: bool,

    /// 同步输入习惯（`.qjz`）。
    pub sync_habits: bool,

    /// 同步自定义短语、屏蔽词与中文释义。
    pub sync_phrases: bool,

    /// 同步用户词库与下载词库。
    pub sync_dicts: bool,

    /// 独立开关：是否同步云服务 API 密钥（默认关）。
    pub sync_api_keys: bool,
}

impl Default for WebdavConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            url: String::new(),
            username: String::new(),
            folder: "hspinput".to_owned(),
            interval_minutes: 60,
            sync_config: true,
            sync_habits: true,
            sync_phrases: true,
            sync_dicts: true,
            sync_api_keys: false,
        }
    }
}
