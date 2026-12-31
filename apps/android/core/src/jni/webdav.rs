//! 安卓 WebDAV 加密同步 JNI 入口：复用 `qingjian_download::webdav::sync_now`（rustls + ChaCha20-Poly1305）。

use std::panic::catch_unwind;
use std::path::Path;

use ::jni::JNIEnv;
use ::jni::objects::{JObject, JString};
use ::jni::sys::jstring;
use qingjian_download::webdav::{self, WebdavConfig, WebdavPaths};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct Request {
    url: String,
    username: String,
    password: String,
    sync_password: String,
    folder: String,
    sync_config: bool,
    sync_habits: bool,
    sync_phrases: bool,
    sync_dicts: bool,
    sync_api_keys: bool,
}

fn to_java(env: &JNIEnv, text: &str) -> jstring {
    env.new_string(text)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_qingjian_inputmethod_core_Native_webdavSyncNow<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    user_dir: JString<'local>,
    request_json: JString<'local>,
) -> jstring {
    let (Ok(user_dir), Ok(raw)) = (
        env.get_string(&user_dir).map(String::from),
        env.get_string(&request_json).map(String::from),
    ) else {
        return to_java(
            &env,
            &json!({"ok": false, "error": "invalid arguments"}).to_string(),
        );
    };
    let result = catch_unwind(|| {
        let req: Request = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let base = Path::new(&user_dir);
        let cfg = WebdavConfig {
            url: req.url,
            username: req.username,
            password: req.password,
            sync_password: req.sync_password,
            folder: req.folder,
            sync_config: req.sync_config,
            sync_habits: req.sync_habits,
            sync_phrases: req.sync_phrases,
            sync_dicts: req.sync_dicts,
            sync_api_keys: req.sync_api_keys,
        };
        let paths = WebdavPaths {
            config_shared: Some(base.join("config-shared.toml")),
            habits_archive: Some(base.join("learning").join("habits.qjz")),
            phrases_tsv: Some(base.join("custom-phrases.tsv")),
            blocked_tsv: Some(base.join("blocked-words.tsv")),
            chinese_gloss_tsv: Some(base.join("chinese-gloss.tsv")),
            user_dicts_dir: Some(base.join("dicts")),
            downloaded_dicts_dir: Some(base.join("downloads").join("dicts")),
            secrets_json: Some(base.join("secrets.json")),
        };
        webdav::sync_now(&cfg, &paths).map_err(|e| e.to_string())
    });
    let payload = match result {
        Ok(Ok(report)) => json!({
            "ok": true,
            "uploaded": report.uploaded,
            "downloaded": report.downloaded,
            "skipped": report.skipped,
            "warnings": report.warnings,
            "logs": report.logs,
            "finished_at": report.finished_at,
        }),
        Ok(Err(err)) => json!({"ok": false, "error": err}),
        Err(_) => json!({"ok": false, "error": "webdav sync panicked"}),
    };
    to_java(&env, &payload.to_string())
}
